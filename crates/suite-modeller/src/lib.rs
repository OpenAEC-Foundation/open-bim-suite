//! The modeller: the five base elements of `bim-core` (point, linear, planar, system and
//! connection) placed with tools on a work plane, and shown as a model of their own.
//!
//! The elements are kept in [`Modeller::model`] as definitions in tile frames. After every change
//! they are evaluated again and shown as one viewer model (a layer per IFC class), which is an
//! entry of `App::models`: selected, hidden, measured and cut like any other model. Its display
//! coordinates are those of the scene it is modelled in.

// the core of the application, under the paths the code of the product has always used
use suite_app::*;

/// The extension traits of this product, under the path the code has always used them by.
#[allow(unused_imports)]
pub(crate) mod ext {
    pub(crate) use super::*;
    pub(crate) mod modeller {
        pub(crate) use crate::sketch::{SegmentExt, SketchOfExt};
        pub(crate) use crate::{CircuitsExt, FallsExt, DormersExt, ExcavationExt, MassingExt, PaintExt, TiesExt, PhasesExt, MatchTypeExt, ModelCommandsExt, ConnectorsExt, FloorLoadsExt, GridNameExt, MeshEditExt, PointMoveExt, StairStudioExt, TraceExt, DrawingSetExt, BarAreasExt, DutchCoverExt, ModelKeyExt, ModellerExt, ModellerExt3, BrowserExt, DesignOptionsExt, Cursor3dExt, CurtainExt, DimRefsExt, LabelsExt, EditExt, ElementPropsExt, ExchangeExt, ExplorerExt, GizmoExt, GrabExt, GridsExt, GripsExt, NumberingExt, JoinAlikeExt, JoinMarksExt, KeyActionsExt, LevelsExt, OpeningsExt, VoidsExt, PilePropsExt, ZonePropsExt, PlacementExt, PlacementExt2, PlacingExt, RebarExt, ReinforcementExt, SelectExt, ModellerServicesExt, ShapeHandlesExt, InSectionExt, RuleDimensionsExt, SketchExt, SlabHandlesExt, SnapsExt, SpacesExt, StructureExt, StructureExt2, TakeOverExt, SectionsExt, TempDimsExt, TopsExt, TopsExt2, TransformExt, TrimExt, TypedLengthExt, TypedMoveExt, TypeFollowExt, TypeSelectExt};
        pub(crate) use crate::ModellerExt2;
    }
}

pub mod align_faces;
pub mod commands;
pub use commands::ModelCommandsExt;
pub mod edit;
pub use edit::EditExt;
pub(crate) mod grips;
pub use grips::GripsExt;
pub use trim::TrimExt;
pub use join_alike::JoinAlikeExt;
pub mod openings;
pub use openings::OpeningsExt;
pub mod voids;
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
pub use element_props::ElementPropsExt;
pub mod phases;
pub use phases::PhasesExt;
pub mod circuits;
pub use circuits::CircuitsExt;
pub mod falls;
pub use falls::FallsExt;
pub mod ties;
pub use ties::TiesExt;
pub mod paint;
pub use paint::PaintExt;
pub mod dormers;
pub use dormers::DormersExt;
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
pub mod spaces;
pub use spaces::SpacesExt;
pub(crate) mod pile_symbols;
pub mod structure;
pub use structure::{StructureExt, StructureExt2};
pub mod temp_dims;
pub use temp_dims::TempDimsExt;
pub mod sketch;
pub use sketch::SketchExt;
mod point_move;
pub use point_move::PointMoveExt;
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
                // the file's library: what this one lacks of it is added
                if let Ok(library) = serde_json::from_value::<bim_library::Library>(library.clone()) {
                    self.library.merge(&library);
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
        let empty = Arc::new(Model::new(PathBuf::from("model.ifcx"), "IFCX", Vec::new()));
        self.set_model(empty.clone());
        self.modeller = Modeller { shown: Some(empty.id), ..self.modeller.anew() };
        // the style kept on this machine, not that of the project that was open
        self.house = crate::app::kinds::library::house::first_style(self.house_styles.clone());
        // the first level, with its floor plan to draw in, as every level added later gets one
        if let Ok(index) = self.document.add_level(level, 0.0) {
            if let Some(path) = self.document.levels().get(index).map(|l| l.path.clone()) {
                self.level_added(&path);
            }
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

    /// Where the cursor's ray meets the plane a drag runs in, through `through`: the level plane
    /// when the view looks down on it, else (an elevation, a section) the upright plane that
    /// faces the view. So what is dragged in a floor plan moves over the floor, and what is
    /// dragged in a section moves along the section and up and down.
    fn drag_plane_point(&self, x: f32, y: f32, width: f32, height: f32, through: DVec3) -> Option<DVec3> {
        /// A view looks from the side when its rays rise or fall less than this (the sine of
        /// their slope).
        const FROM_THE_SIDE: f64 = 0.2;
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let d = inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3() - a;
        let along = d.try_normalize()?;
        let normal = if along.z.abs() >= FROM_THE_SIDE { DVec3::Z } else { DVec3::new(along.x, along.y, 0.0).try_normalize()? };
        let denom = d.dot(normal);
        if denom.abs() < 1e-12 {
            return None;
        }
        let t = (through - a).dot(normal) / denom;
        (t >= 0.0).then(|| a + d * t)
    }

    /// Where a scene point shows in the viewport (logical pixels), if in front of the camera.
    fn on_screen(&self, p: DVec3, width: f32, height: f32) -> Option<(f32, f32)> {
        let c = (self.camera.view_proj(width / height) * self.model_matrix()).project_point3(p.as_vec3());
        ((0.0..=1.0).contains(&c.z)).then(|| ((c.x + 1.0) / 2.0 * width, (1.0 - c.y) / 2.0 * height))
    }

    /// The points of the modelled elements a click snaps to (scene coordinates): ends, corners
    /// and placements.
    fn snap_points(&self) -> Vec<DVec3> {
        self.snap_points_except(ElementId(0))
    }

    /// The points a click snaps to, of every modelled element but `except` (ids start at 1).
    fn snap_points_except(&self, except: ElementId) -> Vec<DVec3> {
        self.snap_marks_except(except).into_iter().map(|(p, _)| p).collect()
    }

    /// The points of [`App::snap_points_except`], each with the kind of snap it is.
    fn snap_marks_except(&self, except: ElementId) -> Vec<(DVec3, snaps::Snap)> {
        use snaps::Snap;
        let grid = self.modeller.model.grid;
        // the 3D cursor, once placed, is a point to land on
        let mut points: Vec<(DVec3, Snap)> = self.cursor3d_snap().into_iter().map(|p| (p, Snap::End)).collect();
        let snaps = self.modeller.snaps;
        // the ends of a line when ends are on, its middle when middles are
        let mut line = |a: DVec3, b: DVec3| {
            if snaps.end {
                points.extend([(a, Snap::End), (b, Snap::End)]);
            }
            if snaps.middle {
                points.push(((a + b) / 2.0, Snap::Middle));
            }
        };
        let (mut corners, mut middles, mut centres) = (Vec::new(), Vec::new(), Vec::new());
        // a run of a building service lands on the open connectors of its kind and service
        if let Some((tool, _)) = self.modeller.tool {
            corners.extend(self.open_connectors(tool).into_iter().map(|c| c.at));
        }
        for e in self.modeller.model.iter().filter(|e| e.id != except) {
            match e.shape_in_project(&grid) {
                Shape::Point(p) => centres.push(p.at),
                // a column or a pile stands upright: in plan its ends are its centre
                Shape::Linear(l) if (l.end - l.start).truncate().length() < 1e-9 => centres.extend([l.start, l.end]),
                Shape::Linear(l) => line(l.start, l.end),
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) => line(start.extend(base), end.extend(base)),
                // a stair: the ends of its line, or the corners of its outline
                Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, mut shape, .. }, .. }) => corners.extend(shape.points_mut().map(|p| p.extend(base))),
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => {
                    let n = outline.len();
                    for k in 0..n {
                        // each corner once: as the start of its edge
                        corners.push(outline[k].extend(top));
                        middles.push(((outline[k] + outline[(k + 1) % n]) / 2.0).extend(top));
                    }
                }
                Shape::System(s) => line(s.start.extend(s.base), s.end.extend(s.base)),
                Shape::Connection(_) => {}
            }
        }
        if snaps.end {
            points.extend(corners.into_iter().map(|p| (p, Snap::End)));
        }
        if snaps.middle {
            points.extend(middles.into_iter().map(|p| (p, Snap::Middle)));
        }
        if snaps.center {
            points.extend(centres.into_iter().map(|p| (p, Snap::Center)));
        }
        if snaps.grid {
            // the project's origin, where a first grid line or wall usually starts
            points.push((DVec3::new(0.0, 0.0, self.work_plane().0), Snap::Grid));
            points.extend(self.grid_snap_points().into_iter().map(|p| (p, Snap::Grid)));
            // where a grid line crosses the side or the axis of a wall or the edge of a floor: a
            // column goes against the inside of a wall on its grid line
            let grids = snaps::SnapsExt::shown_grid_courses(self);
            for (a, b, z) in self.outline_lines(except) {
                for g in &grids {
                    if g.is_curved() {
                        points.extend(g.crossings(&bim_core::Course::straight(a, b)).into_iter().map(|p| (p.extend(z), Snap::Grid)));
                        continue;
                    }
                    let (u, v) = (b - a, g.end - g.start);
                    let det = u.perp_dot(v);
                    if det.abs() < 1e-9 * u.length() * v.length() {
                        continue;
                    }
                    let (t, w) = ((g.start - a).perp_dot(v) / det, (g.start - a).perp_dot(u) / det);
                    if (-1e-6..=1.0 + 1e-6).contains(&t) && (-1e-6..=1.0 + 1e-6).contains(&w) {
                        points.push(((a + u * t).extend(z), Snap::Grid));
                    }
                }
            }
        }
        // where two lines cross (the axes of walls and members, the edges of floors, the grid
        // lines): not for a model of so many lines that the pairs would be slow
        if snaps.intersection {
            let lines = self.snap_lines_except(except);
            if lines.len() <= MOST_CROSSING_LINES {
                let z = self.work_plane().0;
                for ring in snaps::SnapsExt::shown_grid_courses(self).iter().filter(|c| c.is_curved()) {
                    points.extend(lines.iter().flat_map(|(a, b)| ring.crossings(&bim_core::Course::straight(*a, *b))).map(|p| (p.extend(z), Snap::Intersection)));
                }
                for (k, (a, b)) in lines.iter().enumerate() {
                    for (c, d) in &lines[k + 1..] {
                        let (u, v) = (*b - *a, *d - *c);
                        let det = u.perp_dot(v);
                        if det.abs() < 1e-9 * u.length() * v.length() {
                            continue;
                        }
                        let (t, w) = ((*c - *a).perp_dot(v) / det, (*c - *a).perp_dot(u) / det);
                        let inside = |x: f64| (-1e-9..=1.0 + 1e-9).contains(&x);
                        if inside(t) && inside(w) {
                            points.push(((*a + u * t).extend(z), Snap::Intersection));
                        }
                    }
                }
            }
        }
        points
    }

    /// The modelled element whose line passes nearest viewport point (x, y), within
    /// [`NEAR_PIXELS`]: the axis of a wall, a curtain wall or a member (at its foot and at its
    /// top), the edge of a floor. For a click that hits no body: a curtain wall or a beam seen
    /// from above is a few pixels wide, too thin to click on.
    fn element_near(&self, x: f32, y: f32, width: f32, height: f32) -> Option<ElementId> {
        let grid = self.modeller.model.grid;
        let mut best: Option<(f32, ElementId)> = None;
        for e in self.modeller.model.iter() {
            let mut lines: Vec<(DVec3, DVec3)> = Vec::new();
            match e.shape_in_project(&grid) {
                Shape::Linear(l) => lines.push((l.start, l.end)),
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => lines.extend([(start.extend(base), end.extend(base)), (start.extend(base + height), end.extend(base + height))]),
                Shape::System(s) if !s.lies() => lines.extend([(s.start.extend(s.base), s.end.extend(s.base)), (s.start.extend(s.base + s.height), s.end.extend(s.base + s.height))]),
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => {
                    let n = outline.len();
                    lines.extend((0..n).map(|k| (outline[k].extend(top), outline[(k + 1) % n].extend(top))));
                }
                _ => {}
            }
            for (a, b) in lines {
                let (Some(a), Some(b)) = (self.on_screen(a, width, height), self.on_screen(b, width, height)) else { continue };
                let (a, b, c) = (glam::Vec2::new(a.0, a.1), glam::Vec2::new(b.0, b.1), glam::Vec2::new(x, y));
                let along = b - a;
                let t = if along.length_squared() > 0.0 { ((c - a).dot(along) / along.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
                let d = (a + along * t).distance(c);
                if d <= NEAR_PIXELS && best.is_none_or(|(least, _)| d < least) {
                    best = Some((d, e.id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    /// The lines of the outlines of the elements in plan, each with the height it lies at: both
    /// sides and the axis of a wall and of a standing system, the edges of a floor. Not those of
    /// element `except`.
    fn outline_lines(&self, except: ElementId) -> Vec<(DVec2, DVec2, f64)> {
        let grid = self.modeller.model.grid;
        let mut lines = Vec::new();
        let mut band = |start: DVec2, end: DVec2, half: f64, z: f64| {
            let Some(along) = (end - start).try_normalize() else { return };
            let side = along.perp() * half;
            lines.extend([(start, end, z), (start + side, end + side, z), (start - side, end - side, z)]);
        };
        let mut edges = Vec::new();
        for e in self.modeller.model.iter().filter(|e| e.id != except) {
            match e.shape_in_project(&grid) {
                Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) => band(start, end, p.total_thickness() / 2.0, base),
                Shape::System(s) if !s.lies() => band(s.start, s.end, s.member.max_element() / 2.0, s.base),
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => {
                    let n = outline.len();
                    edges.extend((0..n).map(|k| (outline[k], outline[(k + 1) % n], top)));
                }
                _ => {}
            }
        }
        lines.extend(edges);
        lines
    }

    /// A click on the work plane at `p`: onto a point of an element near the cursor, else in line
    /// with the last point when nearly so, else rounded.
    fn snapped(&self, p: DVec3, x: f32, y: f32, width: f32, height: f32) -> DVec3 {
        self.snapped_as(p, x, y, width, height).0
    }

    /// The point of [`App::snapped`], and the kind of snap that took it there (none for a click
    /// that is where it is, rounded).
    fn snapped_as(&self, p: DVec3, x: f32, y: f32, width: f32, height: f32) -> (DVec3, Option<snaps::Snap>) {
        // (the point an arc goes through is held to no direction from the ends of it)
        let bows = self.modeller.grid_tool && self.modeller.grid_curved && self.modeller.points.len() == 2;
        let start = self.modeller.points.last().copied().filter(|_| !bows);
        let constrain = !self.draws_a_rectangle();
        self.snap_endpoint(p, (x, y), (width, height), start, ElementId(0), constrain)
    }

    /// Placement and endpoint editing share snap priorities. During a drag, the
    /// opposite end anchors angular tracking and the original axis is excluded.
    fn snap_endpoint(&self, p: DVec3, (x, y): (f32, f32), (width, height): (f32, f32), start: Option<DVec3>, except: ElementId, constrain: bool) -> (DVec3, Option<snaps::Snap>) {
        let placing = except == ElementId(0);
        let axis = self.modeller.axis_hold.filter(|_| placing);
        let heading = self.modeller.last_heading.filter(|_| placing);
        // every snap off for this one click (F3): the point as it is
        if self.modeller.snaps_off_once {
            return (p, None);
        }
        let (q, kind) = self.snapped_free(p, (x, y), (width, height), start, except);
        // What holds the point to a direction from the last one, whatever it landed on (an end or
        // a line it snapped to is taken across onto it): X or Y typed (that axis), Shift held or
        // Ortho on (the angle steps, strictly, however far off the cursor is; Polar on lets its
        // own soft tracking do instead of Ortho), and Square only (along x or y). Not for what is
        // laid in the rectangle between two clicks.
        let snaps = self.modeller.snaps;
        let Some(from) = start.filter(|_| constrain).map(|f| f.truncate()) else { return (q, kind) };
        let held = if let Some(axis) = axis {
            Some((axis.hold(from, q.truncate()), snaps::Snap::Ortho))
        } else if self.modifiers.shift() || (snaps.ortho && !snaps.polar) {
            Some((self.modeller.angles.lock(from, q.truncate(), heading), snaps::Snap::Ortho))
        } else if snaps.square {
            Some((snaps::squared(from, q.truncate()), snaps::Snap::Square))
        } else {
            None
        };
        match held {
            Some((at, mark)) => (at.extend(q.z), kind.or(Some(mark))),
            None => (q, kind),
        }
    }

    /// Whether the tool on lays its element in the rectangle between its two clicks (a slab, a
    /// lying system, the Wall tool's four walls), whose second click is the far corner: Ortho
    /// does not hold that one to an axis.
    fn draws_a_rectangle(&self) -> bool {
        if self.modeller.grid_tool {
            return false;
        }
        match self.modeller.tool {
            Some((ModelTool::Slab, _)) => true,
            Some((ModelTool::Wall, _)) => self.modeller.placement.rectangle,
            Some((ModelTool::System, _)) => {
                let s = self.modeller.placement.of(ModelTool::System);
                s.kind.as_deref().and_then(|id| self.library.system_type(id)).is_some_and(|t| t.lying.is_some())
            }
            _ => false,
        }
    }

    /// The point of [`App::snapped_as`] before Square only holds it to an axis.
    fn snapped_free(&self, p: DVec3, (x, y): (f32, f32), (width, height): (f32, f32), start: Option<DVec3>, except: ElementId) -> (DVec3, Option<snaps::Snap>) {
        // the nearest point within reach; of those about as near, the kind that goes first
        let near = snaps::best_snap(
            self.snap_marks_except(except)
                .into_iter()
                .filter_map(|(q, kind)| self.on_screen(q, width, height).map(|s| (q, kind, (s.0 - x).hypot(s.1 - y))))
                .filter(|(_, _, d)| *d <= SNAP_PIXELS),
        );
        let snaps = self.modeller.snaps;
        // the corners of the faces of the elements, and the middles of their sides: taken when
        // clearly nearer than a point of an axis (an end, a centre), which goes first
        // (a corner is where the cursor is on the screen at the element's foot or at its top:
        // with perspective the top of a wall does not lie over its foot)
        let mut on_faces: Vec<(DVec2, f64, f64, snaps::Snap)> = Vec::new();
        if snaps.end || snaps.middle {
            for (ring, foot, top) in snaps::SnapsExt::face_outlines_except(self, except) {
                for k in 0..ring.len() {
                    let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                    if snaps.end {
                        on_faces.push((a, foot, top, snaps::Snap::End));
                    }
                    if snaps.middle && a.distance(b) >= 0.3 {
                        on_faces.push(((a + b) / 2.0, foot, top, snaps::Snap::Middle));
                    }
                }
            }
        }
        let seen = |q: DVec2, heights: [f64; 3]| heights.into_iter().filter_map(|z| self.on_screen(q.extend(z), width, height)).map(|s| (s.0 - x).hypot(s.1 - y)).min_by(f32::total_cmp);
        let face = snaps::best_snap(on_faces.into_iter().filter_map(|(q, foot, top, kind)| seen(q, [p.z, foot, top]).map(|d| (q.extend(p.z), kind, d))).filter(|(_, _, d)| *d <= SNAP_PIXELS));
        match (near, face) {
            (Some((_, _, d)), Some((q, kind, on_face))) if on_face + FACE_YIELDS < d => return (DVec3::new(q.x, q.y, p.z), Some(kind)),
            (Some((q, kind, _)), _) => return (DVec3::new(q.x, q.y, p.z), Some(kind)),
            (None, Some((q, kind, _))) => return (DVec3::new(q.x, q.y, p.z), Some(kind)),
            (None, None) => {}
        }
        // the lines to land on: the axes and edges, and the faces of the elements
        // (an axis or an edge about as near as a face goes first: a wall drawn to a wall still
        // meets its axis, and its side when the cursor is clearly on that)
        let lines = || self.snap_lines_except(except).into_iter().chain(snaps::SnapsExt::curved_grid_pieces(self)).map(|l| (l.0, l.1, 0.0_f32));
        let faces = snaps::SnapsExt::face_lines_except(self, except);
        // the foot of the perpendicular from the last point to a line, when the cursor is near it
        if snaps.perpendicular {
            if let Some(from) = start.as_ref() {
                let foot = lines()
                    .filter_map(|(a, b, yields)| {
                        let d = b - a;
                        let t = (from.truncate() - a).dot(d) / d.length_squared();
                        // the foot must lie on the line, and not be the point itself
                        let c = a + d * t;
                        let s = self.on_screen(c.extend(p.z), width, height)?;
                        ((0.0..=1.0).contains(&t) && c.distance(from.truncate()) > 1e-6).then_some((c, (s.0 - x).hypot(s.1 - y), yields))
                    })
                    // the foot on a face, seen at the element's foot or at its top
                    .chain(faces.iter().filter_map(|(a, b, low, high)| {
                        let d = *b - *a;
                        let t = (from.truncate() - *a).dot(d) / d.length_squared();
                        let c = *a + d * t;
                        ((0.0..=1.0).contains(&t) && c.distance(from.truncate()) > 1e-6).then_some(())?;
                        Some((c, seen(c, [p.z, *low, *high])?, FACE_YIELDS))
                    }))
                    .filter(|(_, dist, _)| *dist <= SNAP_PIXELS)
                    .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)));
                if let Some((c, _, _)) = foot {
                    return (c.extend(p.z), Some(snaps::Snap::Perpendicular));
                }
            }
        }
        // where a line from the last point just touches something round
        if let Some(from) = start.filter(|_| snaps.tangent) {
            let touches = snaps::SnapsExt::rounds_except(self, except)
                .into_iter()
                .filter_map(|(centre, radius, foot, top)| Some((snaps::tangent_points(from.truncate(), centre, radius)?, foot, top)))
                .flat_map(|(points, foot, top)| points.map(|q| (q, foot, top)))
                .filter_map(|(q, foot, top)| Some((q, seen(q, [p.z, foot, top])?)))
                .filter(|(_, d)| *d <= SNAP_PIXELS)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((q, _)) = touches {
                return (q.extend(p.z), Some(snaps::Snap::Tangent));
            }
        }
        // the nearest point of a line under the cursor
        if snaps.line {
            // square from the last point onto a line: where the line being drawn, held along x
            // or y, meets it. Both of its coordinates are then exact.
            if let (true, Some(from)) = (snaps.ortho, start.map(|v| v.truncate())) {
                let met = lines()
                    .map(|(a, b, yields)| (a, b, yields, [p.z; 3]))
                    .chain(faces.iter().map(|(a, b, low, high)| (*a, *b, FACE_YIELDS, [p.z, *low, *high])))
                    .flat_map(|(a, b, yields, heights)| {
                        [DVec2::X, DVec2::Y].into_iter().filter_map(move |way| {
                            let d = b - a;
                            let across = d.perp_dot(way);
                            if across.abs() < 1e-9 * d.length() {
                                return None;
                            }
                            let t = (from - a).perp_dot(way) / across;
                            let c = a + d * t;
                            ((-1e-9..=1.0 + 1e-9).contains(&t) && c.distance(from) > 1e-6).then_some((c, yields, heights))
                        })
                    })
                    .filter_map(|(c, yields, heights)| Some((c, seen(c, heights)?, yields)))
                    .filter(|(_, d, _)| *d <= SNAP_PIXELS)
                    .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)));
                if let Some((c, _, _)) = met {
                    return (c.extend(p.z), Some(snaps::Snap::Line));
                }
            }
            let on_line = lines()
                .filter_map(|(a, b, yields)| {
                    let d = b - a;
                    let c = a + d * ((p.truncate() - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                    let c = snaps::on_whole_cm(a, b, c, snaps.round);
                    let s = self.on_screen(c.extend(p.z), width, height)?;
                    Some((c, (s.0 - x).hypot(s.1 - y), yields))
                })
                // the nearest point of a face, where the cursor is on it on the screen: at the
                // element's foot, at its top or on the work plane
                .chain(faces.iter().flat_map(|(a, b, low, high)| {
                    [p.z, *low, *high].into_iter().filter_map(move |z| {
                        let (sa, sb) = (self.on_screen(a.extend(z), width, height)?, self.on_screen(b.extend(z), width, height)?);
                        let (dx, dy) = (sb.0 - sa.0, sb.1 - sa.1);
                        let long = dx * dx + dy * dy;
                        if long < 1e-6 {
                            return None;
                        }
                        let t = (((x - sa.0) * dx + (y - sa.1) * dy) / long).clamp(0.0, 1.0);
                        let off = (sa.0 + dx * t - x).hypot(sa.1 + dy * t - y);
                        // (on whole centimetres along the face, as a free click is)
                        let c = snaps::on_whole_cm(*a, *b, *a + (*b - *a) * t as f64, snaps.round);
                        Some((c, off, FACE_YIELDS))
                    })
                }))
                .filter(|(_, d, _)| *d <= SNAP_PIXELS)
                .min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2)));
            if let Some((c, _, _)) = on_line {
                return (snaps::SnapsExt::on_curved_grid(self, c).extend(p.z), Some(snaps::Snap::Line));
            }
        }
        let (at, kind) = snaps.track(start.map(|v| v.truncate()), p.truncate());
        (at.extend(p.z), kind)
    }

    /// Place the selected appliance type at explicit project coordinates.
    fn place_service_points(&mut self, args: &serde_json::Value) -> Result<serde_json::Value, String> {
        if !self.annotates || !self.modeller.in_modeller || self.active_doc_tab() != 0
            || self.modeller.edit.is_some() || self.modeller.sketch.is_some() || !self.modeller.points.is_empty()
        {
            return Err("Open the Modeller 3D view and finish the current edit first".into());
        }
        let Some((ModelTool::Appliance, label)) = self.modeller.tool else {
            return Err("Select Appliance in the MEP ribbon".into());
        };
        let points = args["points"].as_array().filter(|v| (1..=512).contains(&v.len())).ok_or("Expected 1 to 512 points")?;
        let settings = self.modeller.placement.of(ModelTool::Appliance);
        let role = match args.get("class").and_then(|v| v.as_str()) {
            Some(class) => bim_core::PointRole::APPLIANCES.into_iter().find(|r| r.class() == class).ok_or("Unknown appliance class")?,
            None => settings.appliance,
        };
        let size = serde_json::from_value::<[f64; 3]>(args["size"].clone()).map(DVec3::from_array).map_err(|_| "Expected size [width, depth, height]")?;
        if size.min_element() <= 0.0 { return Err("All sizes must be positive".into()); }
        let level = match args.get("level").and_then(|v| v.as_str()) {
            Some(name) => Some(self.document.levels().iter().find(|l| l.name == name || l.path == name)
                .ok_or_else(|| format!("Unknown level {name}"))?.path.clone()),
            None => self.work_plane().2,
        };
        let mut next = self.modeller.model.clone();
        let mut ids = Vec::new();
        for (i, p) in points.iter().enumerate() {
            let at = serde_json::from_value::<[f64; 3]>(p["at"].clone()).map(DVec3::from_array).map_err(|_| format!("Point {} needs at [x, y, z]", i+1))?;
            let rotation = p["rotation"].as_f64().unwrap_or(0.0).to_radians();
            let shape = Shape::Point(PointDef { at, rotation, size, opening: None, mirrored: false, role });
            let mut element = Element::in_project(&next.grid, p["name"].as_str().unwrap_or(label), level.clone(), shape);
            element.service = self.tool_service(ModelTool::Appliance);
            // of the type picked, where it is the size of that type
            element.object_type = settings.kind.clone().filter(|id| self.library.object_type(id).is_some_and(|t| crate::placement::takes_object(role, t) && DVec3::from_array(t.size).abs_diff_eq(size, 1e-6)));
            element.type_connectors = crate::type_select::connectors_of(&self.library, element.object_type.as_deref());
            ids.push(next.add(element).map_err(|r| format!("Point {}: {}", i+1, r.reason()))?.0);
        }
        self.modeller.model = next;
        self.show_modelled();
        Ok(serde_json::json!({"created": ids}))
    }

    /// Absolute 3D entry for the active services tool. A group is one edit:
    /// validate every axis before publishing it, then resolve the connections
    /// together so the result does not depend on the input order.
    fn place_service_runs(&mut self, args: &serde_json::Value) -> Result<serde_json::Value, String> {
        if !self.annotates || !self.modeller.in_modeller || self.active_doc_tab() != 0
            || self.modeller.edit.is_some() || self.modeller.sketch.is_some() || !self.modeller.points.is_empty()
        {
            return Err("Open the Modeller 3D view and finish the current edit first".into());
        }
        let Some((tool @ ModelTool::Linear(kind), label)) = self.modeller.tool.filter(|(t, _)| matches!(t,ModelTool::Linear(k) if k.is_member() || k.is_service())) else {
            return Err("Choose a beam, column, duct, pipe or cable tray".into());
        };
        let runs = args["runs"].as_array().filter(|v| (1..=512).contains(&v.len())).ok_or("Expected 1 to 512 runs")?;
        let settings = self.modeller.placement.of(tool);
        let service = self.tool_service(tool);
        let mut next = self.modeller.model.clone();
        let mut ids = Vec::new();
        for (i, run) in runs.iter().enumerate() {
            let point = |key: &str| -> Result<DVec3, String> {
                serde_json::from_value::<[f64; 3]>(run[key].clone()).map(DVec3::from_array)
                    .map_err(|_| format!("Run {} needs {} [x, y, z] in metres", i + 1, key))
            };
            let (start, end) = (point("start")?, point("end")?);
            let dimension = |key: &str, fallback| match run.get(key) {
                None => Ok(fallback),
                Some(v) => v.as_f64().filter(|q| *q > 0.0).ok_or_else(|| format!("Invalid {key} on run {}", i+1)),
            };
            let width = dimension("width", settings.width)?;
            let depth = dimension("depth", settings.depth)?;
            let series=settings.kind.as_deref().and_then(|id|self.library.service_type(id))
                .filter(|t|Some(t.carrier)==kind.carrier() && (t.section==bim_library::service::Section::Round)==kind.is_round(settings.round));
            let size=series.and_then(|t|t.sizes.iter().find(|s|(s.width-width).abs()<1e-6 && (kind.is_round(settings.round) || (s.height-depth).abs()<1e-6)));
            let profile = if kind.is_member() { ProfileDef::Rectangle { width, height:depth } } else { run_profile(series, kind, settings.round, width, depth, size.map(|s|s.wall)) };
            let line = LinearDef { start, end, profile, roll: 0.0, role: kind.service_role() };
            let level = match run.get("level").and_then(|v| v.as_str()) {
                Some(name) => Some(self.document.levels().iter().find(|l| l.name == name || l.path == name)
                    .ok_or_else(|| format!("Unknown level {name}"))?.path.clone()),
                None => self.work_plane().2,
            };
            let name = run["name"].as_str().unwrap_or(label);
            let mut element = Element::in_project(&next.grid, name, level, Shape::Linear(line));
            element.service = service;
            if size.is_some() { element.service_type = settings.kind.clone(); }
            ids.push(next.add(element).map_err(|r| format!("Run {}: {}", i + 1, r.reason()))?);
        }
        // an upright run among them turns its profile as the level run it meets lies, whichever
        // of the two was given first
        if kind.has_risers() {
            for &id in &ids {
                let Some(mut element) = next.get(id).cloned() else { continue };
                let Shape::Linear(run) = element.shape_in_project(&next.grid) else { continue };
                if (run.end - run.start).truncate().length() > 1e-6 || (run.end.z - run.start.z).abs() < 1e-6 {
                    continue;
                }
                let Some(flat) = level_run_at(&next, kind, &run, Some(id)) else { continue };
                if let Shape::Linear(l) = &mut element.shape {
                    l.roll = upright_roll(flat, run.end.z > run.start.z);
                }
                next.replace(element).map_err(|r| r.reason().to_string())?;
            }
        }
        let before: std::collections::HashSet<_> = next.iter().map(|e| e.id).collect();
        self.modeller.model = next;
        self.joins_follow(&ids);
        self.show_modelled();
        let fittings: Vec<_> = self.modeller.model.iter().filter(|e| !before.contains(&e.id) && matches!(e.shape, Shape::Connection(_))).map(|e| e.id.0).collect();
        Ok(serde_json::json!({"created": ids.iter().map(|id| id.0).collect::<Vec<_>>(), "connections": fittings}))
    }

    /// Project a metric work-plane point onto the active viewport, then use the GUI placement path.
    fn place_model_point(&mut self, x: f64, y: f64, rotation: Option<f64>, mirrored: Option<bool>) -> Result<serde_json::Value, String> {
        let plan = self.shown_view().is_some_and(|view| self.document.plan(view).is_some());
        if !self.annotates || !self.modeller.in_modeller || (self.active_doc_tab() != 0 && !plan) {
            return Err("Open the Modeller 3D view or a floor plan first".into());
        }
        // a sketch that is open takes the point: of a floor's outline in plan, of a wall's in its
        // face, along it from its start and up from its foot
        if self.modeller.sketch.is_some() {
            let lines = self.sketch_place_at(DVec2::new(x, y)).ok_or("No line of the sketch at that point, or a sketch tool that takes no points: press Line, Rectangle, Circle, Arc or Trim first, or Escape to select a line")?;
            let sketch = self.modeller.sketch.as_ref();
            let point = sketch.map_or(DVec3::new(x, y, self.work_plane().0), |s| s.lift(DVec2::new(x, y)));
            return Ok(serde_json::json!({"point": point.to_array(), "snap": null, "created": [], "sketch_lines": lines, "selected_lines": sketch.map_or(0, |s| s.chosen().len())}));
        }
        if self.modeller.grid_tool {
            let target = DVec3::new(x, y, self.work_plane().0);
            let (w, h) = self.viewport_size;
            let (px, py) = self.on_screen(target, w, h).filter(|(a, b)| (0.0..w).contains(a) && (0.0..h).contains(b)).ok_or("Point outside the current viewport")?;
            self.modeller.exact = Some(target);
            let (p, snap) = self.snapped_as(target, px, py, w, h);
            self.modeller.exact = None;
            let before = self.modeller.model.grids().len();
            let point = self.grid_point(p);
            if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
            return Ok(serde_json::json!({
                "point": point.to_array(), "snap": snap.map(|s| s.label(openaec_ui::Language::English)),
                "created": [], "grid_line": (self.modeller.model.grids().len() > before).then_some(before), "started": !self.modeller.points.is_empty(), "grid_created": !self.modeller.grid_tool
            }));
        }
        if self.modeller.rebar_tool.is_some() {
            // a reinforcement tool: the element under the point, then the ends of its line or stretch
            let z = self.defined().filter(|_| self.modeller.rebar_on.is_some()).map_or(self.work_plane().0, |e| match e.shape_in_project(&self.modeller.model.grid) {
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) => top,
                _ => self.work_plane().0,
            });
            let target = DVec3::new(x, y, z);
            let (w, h) = self.viewport_size;
            let (px, py) = self.on_screen(target, w, h).filter(|(a, b)| (0.0..w).contains(a) && (0.0..h).contains(b)).ok_or("Point outside the current viewport")?;
            self.modeller.exact = Some(target);
            let first = self.modeller.rebar_on.is_none();
            let _ = self.update(crate::app::Message::Navigate(crate::viewport::Navigate::Pick { x: px, y: py, width: w, height: h, add: false }));
            // a point on the very edge of a slab hits nothing on the screen: the slab it lies on
            // takes it (as long as no other element was hit)
            if let (true, None, Some(tool)) = (first, self.modeller.rebar_on, self.modeller.rebar_tool) {
                let q = DVec2::new(x, y);
                let slab = self.modeller.model.iter().filter_map(|e| match e.shape_in_project(&self.modeller.model.grid) {
                    Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, slope: None, .. }, .. }) if e.nets.is_some() && (top - z).abs() < 0.05 => {
                        (bim_core::predicates::point_in_ring(q, &outline) != bim_core::predicates::Inside::Outside).then_some(e.id)
                    }
                    _ => None,
                }).next();
                if let Some(id) = slab.filter(|_| matches!(tool, crate::rebar::RebarTool::Hairpins | crate::rebar::RebarTool::Bars)) {
                    self.select_modelled(id);
                    crate::rebar::RebarExt::rebar_first(self, tool, px, py, w, h);
                }
            }
            self.modeller.exact = None;
            if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
            let on = self.defined().ok_or("No element that takes reinforcement under that point")?;
            return Ok(serde_json::json!({"point": target.to_array(), "snap": null, "created": [], "element": on.id.0, "started": self.modeller.rebar_on.is_some(), "extras": on.extras.len()}));
        }
        let (tool, _) = self.modeller.tool.ok_or("Choose a modelling tool in the ribbon first")?;
        if tool.on_face() {
            // on the face of the wall or slab under the point, in plan
            let before = self.modeller.model.iter().map(|e| e.id.0).max().unwrap_or(0);
            self.place_cast_in_plan(DVec2::new(x, y));
            if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
            let created: Vec<_> = self.modeller.model.iter().filter(|e| e.id.0 > before).map(|e| e.id.0).collect();
            if created.is_empty() { return Err("No wall or slab under that point".into()) }
            return Ok(serde_json::json!({"point": [x, y, self.work_plane().0], "snap": null, "created": created}));
        }
        if tool.opens() {
            // a door or a window with the way its width runs given: it stands there, its foot's
            // middle at the point, and cuts the walls it stands in
            let degrees = rotation.ok_or("A door or a window is clicked on a wall in the viewport (pick), or placed here with rotation: the way its width runs, in degrees from the x axis")?;
            let before = self.modeller.model.iter().map(|e| e.id.0).max().unwrap_or(0);
            self.place_opening_at(tool, x, y, degrees.to_radians(), mirrored);
            if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
            let created: Vec<_> = self.modeller.model.iter().filter(|e| e.id.0 > before).map(|e| e.id.0).collect();
            return Ok(serde_json::json!({"point": [x, y, self.work_plane().0], "snap": null, "created": created}));
        }
        let (z, _, _) = self.work_plane();
        let (w, h) = self.viewport_size;
        let target = DVec3::new(x, y, z);
        let (px, py) = self.on_screen(target, w, h).filter(|(a,b)| (0.0..w).contains(a) && (0.0..h).contains(b)).ok_or("Point outside the current viewport")?;
        let before = self.modeller.model.iter().map(|e| e.id.0).max().unwrap_or(0);
        self.modeller.exact = Some(target);
        let clicked = self.click_work_plane(tool, px, py, w, h);
        self.modeller.exact = None;
        let (point, snap) = clicked.ok_or("The work plane is edge-on")?;
        if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
        let created: Vec<_> = self.modeller.model.iter().filter(|e| e.id.0 > before).map(|e| e.id.0).collect();
        Ok(serde_json::json!({"point": point.to_array(), "snap": snap.map(|s| s.label(openaec_ui::Language::English)), "created": created}))
    }

    /// A click in the viewport while a tool is on.
    fn model_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let Some((tool, name)) = self.modeller.tool else { return };
        if tool.opens() {
            return self.place_opening(tool, x, y, width, height);
        }
        if tool.on_face() {
            return self.place_cast_in(x, y, width, height);
        }
        if self.place_in_run(tool, name, x, y, width, height) {
            return;
        }
        if self.section_click(tool, name, x, y, width, height) {
            return;
        }
        let _ = self.click_work_plane(tool, x, y, width, height);
    }

    fn click_work_plane(&mut self, tool: ModelTool, x: f32, y: f32, width: f32, height: f32) -> Option<(DVec3, Option<snaps::Snap>)> {
        let (_, name) = self.modeller.tool?;
        let (z, _, level) = self.work_plane();
        let p = self.plane_point(x, y, width, height, z)?;
        let mut steps = crate::frame_log::steps("a click of a tool");
        let (p, snap) = self.snapped_as(p, x, y, width, height);
        steps.done("snap");
        // F3 switched every snap off for this click only
        self.modeller.snaps_off_once = false;
        // a point given in metres (see `place_model_point`) is taken as given where no snap
        // moved it: the way through the screen and back costs it its last digits
        let p = match self.modeller.exact.take() {
            Some(given) if snap.is_none() && p.distance(given) < 1e-4 => given,
            _ => p,
        };
        let end = self.drawing_end(Some(p)).unwrap_or(p);
        let (p, snap) = if end == p { (p, snap) } else { (end, None) };
        // walls as a rectangle: the second click is the opposite corner, and four walls go
        // round, each from the end of the one before, as a chain does
        if tool == ModelTool::Wall && self.modeller.placement.rectangle {
            let Some(&a) = self.modeller.points.first() else {
                self.modeller.points.push(p);
                self.modeller.refusal = None;
                return Some((p, snap));
            };
            if (a.x - p.x).abs() < 1e-6 || (a.y - p.y).abs() < 1e-6 {
                return Some((p, snap));
            }
            let chained = std::mem::replace(&mut self.modeller.placement.chain, true);
            self.modeller.points.clear();
            self.modeller.placement.last_wall = None;
            for corner in [a, DVec3::new(p.x, a.y, a.z), DVec3::new(p.x, p.y, a.z), DVec3::new(a.x, p.y, a.z), a] {
                self.model_point(tool, name, level.clone(), corner);
            }
            self.modeller.points.clear();
            self.modeller.placement.last_wall = None;
            self.modeller.placement.chain = chained;
            return Some((p, snap));
        }
        self.model_point(tool, name, level, p);
        steps.done("point");
        Some((p, snap))
    }

    /// The next point of `tool`, already snapped: with its last point the element is placed.
    fn model_point(&mut self, tool: ModelTool, name: &'static str, level: Option<String>, p: DVec3) {
        // the first point of a new run has no last segment to count the angles from, or to meet
        if self.modeller.points.is_empty() {
            self.modeller.last_heading = None;
            self.modeller.placement.last_wall = None;
        }
        self.modeller.axis_hold = None;
        self.modeller.length_typed.clear();
        self.modeller.points.push(p);
        self.modeller.refusal = None;
        if self.modeller.points.len() < tool.clicks() {
            return;
        }
        let (a, b) = (self.modeller.points[0], *self.modeller.points.last().unwrap());
        let heading = (b - a).truncate().try_normalize().map(|d| d.y.atan2(d.x).to_degrees());
        let mut shape = self.shape_for(tool, a, b);
        self.turn_upright(tool, &mut shape);
        let reduced = self.keep_side_flush(tool, &mut shape);
        // a wall on a face or a run on its side, chained: the last one's end goes to where the
        // axes cross
        let joined = match (&shape, self.modeller.placement.last_wall.filter(|_| self.modeller.points.len() > 1)) {
            (Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, .. }, .. }), Some(last)) if tool == ModelTool::Wall => Some((last, *start)),
            (Shape::Linear(run), Some(last)) => self.chained_run().filter(|(_, end, _)| end.distance(run.start.truncate()) > 1e-6).map(|_| (last, run.start.truncate())),
            _ => None,
        };
        self.modeller.points.clear();
        if let Some((last, start)) = joined {
            self.move_wall_end(last, start);
        }
        let name = self.placed_name(tool, name);
        // a run of a service starting where one ends at another height: a riser between them
        let service = match &shape {
            Shape::Linear(run) => self.run_service(tool, run.start, run.end),
            _ => self.tool_service(tool),
        };
        // (an eccentric reducer takes the step between two sizes itself)
        if let Some(riser) = (!reduced).then(|| self.riser_to(tool, service, &shape)).flatten() {
            let _ = self.add_element_served(name, level.clone(), None, service, riser);
        }
        // and one from each end that is over or under a connector of an appliance
        let to_connectors = self.risers_to_connectors(tool, &shape);
        let rise = if let Shape::Linear(l) = &shape { l.end.z - l.start.z } else { 0.0 };
        let connector_level = level.clone();
        // with no height typed, what stands reaches the level above, when there is one
        let storey = (matches!(tool, ModelTool::Wall | ModelTool::System) || tool.linear_kind().is_some_and(|k| reference(k) == Reference::Stands)) && self.modeller.placement.of(tool).height.is_none() && tops::has_top(&shape);
        let top = if storey { self.level_above(level.as_deref()).map(|level| bim_core::Top { level, offset: 0.0 }) } else { None };
        // a column or a beam takes the strip's strength class
        let grade = self.modeller.placement.of(tool).grade.filter(|_| tool.linear_kind().is_some_and(bim_core::LinearKind::takes_grade));
        let pile = tool.linear_kind() == Some(bim_core::LinearKind::Pile);
        let added = self.add_typed_element(name, level, top, service, shape, pile, None, None, None);
        if let (Ok(id), Some(grade)) = (&added, grade) {
            if let Some(mut graded) = self.modeller.model.get(*id).cloned() {
                graded.grade = Some(grade);
                let _ = self.modeller.model.replace(graded);
                self.show_modelled();
            }
        }
        match added {
            Ok(id) if tool.service().is_some() => {
                self.modeller.placement.last_wall = None;
                self.modeller.placement.risen(tool, a.truncate().distance(b.truncate()) < 1e-6, rise);
                // a run that ended on a connector is done: the chain stops there
                let ended = to_connectors.iter().any(|r| matches!(r, Shape::Linear(l) if (l.start - b).truncate().length() < 1e-6));
                for riser in to_connectors {
                    let _ = self.add_element_served(name, connector_level.clone(), None, service, riser);
                }
                if self.modeller.placement.chain && !ended {
                    self.modeller.placement.last_wall = Some(id);
                    self.modeller.points = vec![b];
                    self.modeller.last_heading = heading.or(self.modeller.last_heading);
                }
            }
            Ok(id) if tool.chains() && self.modeller.placement.chain => {
                self.modeller.points = vec![b];
                self.modeller.last_heading = heading.or(self.modeller.last_heading);
                self.modeller.placement.last_wall = (tool == ModelTool::Wall).then_some(id);
            }
            Ok(_) => self.modeller.placement.last_wall = None,
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// The riser a run of a building service needs before it: when `shape`, a run `tool` is
    /// about to place, starts straight above or below the end of a run of the same kind and
    /// service (and it starts on none), a vertical run of that one's profile from that end to the
    /// start. A rectangular riser keeps its width across the run it comes from.
    fn riser_to(&self, tool: ModelTool, service: Option<bim_core::Service>, shape: &Shape) -> Option<Shape> {
        let kind = tool.linear_kind().filter(|k| k.has_risers())?;
        let Shape::Linear(run) = shape else { return None };
        // a run that is a riser itself needs none before it
        if (run.end - run.start).truncate().length() < 1e-6 {
            return None;
        }
        let grid = self.modeller.model.grid;
        let mut found: Option<(DVec3, DVec3, ProfileDef)> = None;
        for e in self.modeller.model.iter() {
            let Shape::Linear(l) = e.shape_in_project(&grid) else { continue };
            if e.linear_kind() != Some(kind) || e.service != service {
                continue;
            }
            // it starts on a run (a riser passing by, say): that is where it joins
            if bim_core::join::to_segment(run.start, l.start, l.end) < 1e-3 {
                return None;
            }
            for (end, other) in [(l.start, l.end), (l.end, l.start)] {
                let apart = end - run.start;
                if apart.truncate().length() > 1e-3 {
                    continue;
                }
                if apart.z.abs() < 1e-6 {
                    return None;
                }
                if found.as_ref().is_none_or(|(at, ..)| apart.z.abs() < (*at - run.start).z.abs()) {
                    found = Some((end, end - other, l.profile.clone()));
                }
            }
        }
        let (from, along, profile) = found?;
        let flat = along.truncate().try_normalize().or_else(|| (run.end - run.start).truncate().try_normalize())?;
        Some(vertical_run(kind, from, run.start, profile, upright_roll(flat, run.start.z > from.z)))
    }

    /// An upright run of a service drawn on the end of a level one (both clicks on one point, with
    /// a rise) turns its profile as that one lies: its width across it, so the bend between them
    /// does not twist. One that meets no level run stays as it is.
    fn turn_upright(&self, tool: ModelTool, shape: &mut Shape) {
        let (Shape::Linear(run), Some(kind)) = (shape, tool.linear_kind().filter(|k| k.has_risers())) else { return };
        if (run.end - run.start).truncate().length() > 1e-6 || (run.end.z - run.start.z).abs() < 1e-6 || run.roll != 0.0 {
            return;
        }
        if let Some(flat) = level_run_at(&self.modeller.model, kind, run, None) {
            run.roll = upright_roll(flat, run.end.z > run.start.z);
        }
    }

    /// Adds an element defined in scene coordinates, named `name` and a number, and shows it.
    fn add_element(&mut self, name: &str, level: Option<String>, shape: Shape) -> Result<ElementId, Refusal> {
        self.add_element_reaching(name, level, None, shape)
    }

    /// As [`App::add_element`], the element reaching `top` with its top (see `tops`).
    fn add_element_reaching(&mut self, name: &str, level: Option<String>, top: Option<bim_core::Top>, shape: Shape) -> Result<ElementId, Refusal> {
        self.add_element_served(name, level, top, None, shape)
    }

    /// As [`App::add_element_reaching`], the element of `service` when one is given: it joins
    /// only what is of its own service or of none.
    fn add_element_served(&mut self, name: &str, level: Option<String>, top: Option<bim_core::Top>, service: Option<bim_core::Service>, shape: Shape) -> Result<ElementId, Refusal> {
        self.add_typed_element(name, level, top, service, shape, false, None, None, None)
    }

    fn add_typed_element(&mut self, name: &str, level: Option<String>, top: Option<bim_core::Top>, service: Option<bim_core::Service>, shape: Shape, pile: bool, fitted: Option<bim_core::fitted::FittedForm>, source: Option<Box<std::collections::BTreeMap<String,String>>>, surface: Option<Box<bim_core::surface::Surface>>) -> Result<ElementId, Refusal> {
        let grid = self.modeller.model.grid;
        let mut element = Element::in_project(&grid, name, level, shape);
        element.source = source;
        element.surface = surface;
        element.phase.made = self.phase_drawn_in();
        use bim_core::studio::StudioDesign;
        if matches!((&element.shape,self.modeller.placement.studio.as_deref()),
            (Shape::Point(bim_core::PointDef{opening:Some(_),..}),Some(StudioDesign::Frame{..} | StudioDesign::Assembly{frame_id:Some(_),..})) |
            (Shape::Planar(PlanarDef{form:PlanarForm::Stair{..},..}),Some(StudioDesign::Stair{..} | StudioDesign::Assembly{frame_id:None,..}))) {
            element.studio = self.modeller.placement.studio.clone();
        }
        if let Some((tool,_)) = self.modeller.tool.filter(|_| matches!(element.shape,Shape::Point(_))) {
            element.object_type = self.modeller.placement.of(tool).kind.filter(|id|self.library.object_type(id).is_some());
            element.type_connectors = crate::type_select::connectors_of(&self.library, element.object_type.as_deref());
        }
        if element.void_form().is_some() {
            let s = self.modeller.placement.of(ModelTool::Void);
            element.void = Some(bim_core::VoidForm { draft: s.depth, left: s.mirrored, round: s.round, ..Default::default() });
        }
        element.fitted = fitted;
        if pile { element.kind_data.pile_mut(); }
        element.top = top;
        element.service = service;
        if let Some((tool,_)) = self.modeller.tool.filter(|(tool,_)| tool.service().is_some()) {
            if matches!(&element.shape, Shape::Linear(_)) {
                element.service_type = self.modeller.placement.of(tool).kind;
            }
        }
        // a build-up the library lacks (a material and a thickness of the strip) is added to it,
        // and is the type the tool goes on with
        if let Some(own) = self.keep_build_up(&element.shape) {
            if let Some((tool, _)) = self.modeller.tool.filter(|(tool, _)| matches!(tool, ModelTool::Wall | ModelTool::Slab)) {
                let mut s = self.modeller.placement.of(tool);
                s.kind = Some(own);
                self.modeller.placement.set(tool, s);
            }
        }
        // numbered per IFC class: Wall 1, Wall 2, Slab 1
        let number = self.modeller.model.iter().filter(|e| e.class() == element.class()).count() + 1;
        element.name = self.modeller.model.free_name(name, number);
        let mut steps = crate::frame_log::steps("an element more");
        let id = self.modeller.model.add(element)?;
        steps.done("add");
        self.joins_follow(&[id]);
        steps.done("joins");
        self.show_modelled();
        steps.done("shown");
        Ok(id)
    }

    /// Adds the build-up of `shape` to the library when it lacks it; the id of the one added.
    fn keep_build_up(&mut self, shape: &Shape) -> Option<String> {
        let Shape::Planar(PlanarDef { build_up: Some(b), form, .. }) = shape else { return None };
        if self.library.buildup(&b.id).is_some() {
            return None;
        }
        let role = match form {
            PlanarForm::Slab { role, .. } => crate::placement::slab_role(*role),
            _ => bim_library::Role::Wall,
        };
        let layers = b.layers.iter().map(|l| bim_library::Layer::new(&l.material, l.thickness)).collect();
        self.library.add_buildup(bim_library::BuildUp::new(&b.id, role, layers)).ok().map(|()| b.id.clone())
    }

    /// The joins follow a change of elements `changed`: joins whose members parted go, and their
    /// ends that meet another linear element get one (see `bim_core::Model::update_joins`).
    fn joins_follow(&mut self, changed: &[ElementId]) {
        let word = if self.modeller.join_word.is_empty() { "Connection" } else { self.modeller.join_word };
        let (added, _) = self.modeller.model.update_joins(word, Some(changed));
        for id in &added {
            self.fit_to_type(*id);
        }
        self.name_fittings(added);
    }

    /// Names the fittings `added` for what they are, each kind numbered separately, also when
    /// several are added at once.
    fn name_fittings(&mut self, added: Vec<ElementId>) {
        if added.is_empty() { return; }
        let mut used: std::collections::HashSet<_> = self.modeller.model.iter()
            .filter(|e| matches!(&e.shape, Shape::Connection(c) if c.kind.is_fitting()))
            .map(|e| e.name.clone()).collect();
        // (the last is of the crosses: a tee with a branch more)
        let mut numbers = [0usize; bim_library::meeting::Meeting::FITTINGS.len() + 1];
        for id in added {
            let Some(mut e) = self.modeller.model.get(id).cloned() else { continue };
            let Shape::Connection(c) = &e.shape else { continue };
            let Some((own, meeting)) = c.kind.meeting().and_then(|m| bim_library::meeting::Meeting::FITTINGS.iter().position(|f| *f == m).map(|i| (i, m))) else { continue };
            let cross = meeting == bim_library::meeting::Meeting::Tee && !c.others.is_empty();
            let (own, word, english) = if cross { (numbers.len() - 1, self.modeller.cross_word, "Cross") } else { (own, self.modeller.fitting_words[own], meeting.english()) };
            let word = Some(word).filter(|w| !w.is_empty()).unwrap_or(english);
            loop {
                numbers[own] += 1;
                e.name = format!("{word} {}", numbers[own]);
                if used.insert(e.name.clone()) { break; }
            }
            let _ = self.modeller.model.replace(e);
        }
    }

    /// The modelled elements among the selection, in pick order.
    fn selected_modelled_impl(&self) -> Vec<ElementId> {
        let (Some(model), Some(shown)) = (&self.model, self.modeller.shown) else { return Vec::new() };
        let Some(entry) = self.models.iter().position(|e| e.model.id == shown) else { return Vec::new() };
        // a model shown alone keeps its own ids
        let entry = if self.models.len() == 1 { 0 } else { entry as u32 };
        self.sel
            .items()
            .iter()
            .filter_map(|item| match item {
                Pickable::Element(id) => {
                    let key = model.element_key(*id);
                    // a space is made from the walls: no element of the modelled project
                    (key.model == entry && key.source < spaces::SPACE_IDS).then_some(ElementId(key.source))
                }
                Pickable::Layer(_) => None,
            })
            .filter(|id| self.modeller.model.get(*id).is_some())
            .collect()
    }

    /// How many modelled linear elements are selected.
    fn selected_linear(&self) -> usize {
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() == bim_core::BaseKind::Linear)).count()
    }

    /// The through member is picked first. End-to-end and planar tools keep
    /// their two-member rules.
    fn selected_node_kind(&self) -> Option<bim_core::LinearKind> {
        let picked = self.selected_modelled();
        if picked.len()<2 {return None}
        let first = self.modeller.model.get(picked[0])?.linear_kind()?;
        (picked.iter().all(|id|self.modeller.model.get(*id).and_then(|e|e.linear_kind()).is_some_and(|k|k.runs_with(first)))
            && (first.is_service() || (first.is_member() && picked.len()>2))).then_some(first)
    }

    /// Two linear members, two building systems or two walls can meet at a butt joint.
    fn selected_joinable(&self) -> bool {
        let picked = self.selected_modelled();
        let mut elements = picked.iter().filter_map(|id| self.modeller.model.get(*id))
            .filter(|e| e.base() != bim_core::BaseKind::Connection);
        let (Some(a), Some(b), None) = (elements.next(), elements.next(), elements.next()) else { return false };
        a.base() == b.base() && (matches!(a.base(), bim_core::BaseKind::Linear | bim_core::BaseKind::System)
            || (a.shape.is_wall() && b.shape.is_wall()))
    }

    /// How many modelled elements with a body (not connections) are selected.
    fn selected_bodies(&self) -> usize {
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() != bim_core::BaseKind::Connection)).count()
    }

    /// Joins the steel frame of the model: every place two steel members meet without a
    /// connection gets the one that fits there, sized from their profiles, in one step. The
    /// status line says how many of each were made and how many the model refused.
    fn connect_frame(&mut self) {
        use bim_core::frame_joints::Meeting;
        let done = self.modeller.model.connect_frame();
        if done.made.is_empty() && done.refused.is_empty() {
            self.status = crate::app::Status::Loaded("No steel members meet without a connection: nothing to join".to_string());
            return;
        }
        self.modeller.refusal = done.refused.first().map(|(_, why)| *why);
        self.show_modelled();
        let count = |name: &str| done.made.iter().filter(|(_, m)| m.name() == name).count();
        let mut said: Vec<String> = [Meeting::OnFlange, Meeting::OnWeb, Meeting::InLine, Meeting::Foot, Meeting::Brace]
            .into_iter()
            .map(|m| (count(m.name()), m.name().to_lowercase()))
            .filter(|(n, _)| *n > 0)
            .map(|(n, name)| format!("{n} {name}{}", if n == 1 { "" } else { "s" }))
            .collect();
        if !done.refused.is_empty() {
            said.push(format!("{} could not be made", done.refused.len()));
        }
        self.status = crate::app::Status::Loaded(format!("Steel frame joined: {}", said.join(", ")));
    }

    /// Joins the two selected members, walls or systems: the first is the
    /// primary.
    fn connect_selected(&mut self, kind: ConnectionKind, name: &str) {
        if let Some(base)=self.selected_node_kind().filter(|_| matches!(kind,ConnectionKind::Butt|ConnectionKind::ButtToProfile|ConnectionKind::EndPlate(_)|ConnectionKind::FinPlate(_))) {
            let ids=self.selected_modelled();
            let kind=if base.is_service() {
                if kind!=ConnectionKind::Butt {self.modeller.refusal=Some(Refusal::NotLinear);return}
                ConnectionKind::Tee(bim_core::join::Tee::of(base.service_role()))
            } else {kind};
            match self.modeller.model.connect_node(&ids,kind,name) {
                Ok(id)=>{self.modeller.refusal=None;self.show_modelled();self.select_modelled(id);}
                Err(reason)=>self.modeller.refusal=Some(reason),
            }
            return;
        }
        // a join takes two linear elements, butt or apart also two building systems (the kernel
        // refuses a mixed pair); a cut any two with a body, the first cutting the second
        let fits = |e: &Element| match kind {
            ConnectionKind::Cut => e.base() != bim_core::BaseKind::Connection,
            ConnectionKind::Butt | ConnectionKind::Apart => matches!(e.base(), bim_core::BaseKind::Linear | bim_core::BaseKind::System) || e.shape.is_wall(),
            ConnectionKind::Mitre | ConnectionKind::ButtToProfile | ConnectionKind::EndPlate(_) | ConnectionKind::FinPlate(_) | ConnectionKind::Gusset(_) | ConnectionKind::Bend(_) | ConnectionKind::Tee(_) | ConnectionKind::Transition(_) | ConnectionKind::Cap(_) | ConnectionKind::Splice(_) | ConnectionKind::BasePlate(_) | ConnectionKind::Joint(_) => e.base() == bim_core::BaseKind::Linear,
        };
        let picked: Vec<ElementId> = self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(fits)).collect();
        let [primary, secondary] = picked[..] else {
            self.modeller.refusal = Some(if kind == ConnectionKind::Cut { Refusal::NoBody } else { Refusal::NotLinear });
            return;
        };
        // two members joined already: their join takes the new kind (and this order)
        let pair = |c: &ConnectionDef| c.kind != ConnectionKind::Cut && ((c.primary, c.secondary) == (primary, secondary) || (c.primary, c.secondary) == (secondary, primary));
        let existing = self.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if pair(c))).cloned();
        if let Some(mut joined) = existing.filter(|_| kind != ConnectionKind::Cut) {
            joined.shape = Shape::Connection(ConnectionDef::new(kind, primary, secondary));
            match self.modeller.model.replace(joined) {
                Ok(()) => self.show_modelled(),
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        }
        let level = self.modeller.model.get(primary).and_then(|e| e.level.clone());
        if let Err(refusal) = self.add_element(name, level, Shape::Connection(ConnectionDef::new(kind, primary, secondary))) {
            self.modeller.refusal = Some(refusal);
        }
    }

    /// Joins the selected members with all they meet, as when they are drawn now: also where a
    /// join was taken away, and a pile cap that a beam sawed off is whole again.
    fn join_again(&mut self) {
        let ids: Vec<ElementId> = self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() == bim_core::BaseKind::Linear)).collect();
        if ids.is_empty() {
            self.modeller.refusal = Some(Refusal::NotLinear);
            return;
        }
        let block = |id: ElementId| self.modeller.model.get(id).is_some_and(|e| matches!(&e.shape, Shape::Linear(l) if bim_core::is_block(l)));
        let sawed: Vec<ElementId> = self
            .modeller
            .model
            .iter()
            .filter(|e| matches!(&e.shape, Shape::Connection(c) if c.kind == ConnectionKind::Butt && c.members().any(|m| ids.contains(&m)) && block(c.secondary) && !block(c.primary)))
            .map(|e| e.id)
            .collect();
        for id in sawed {
            self.modeller.model.remove(id);
        }
        self.modeller.refusal = None;
        self.joins_follow(&ids);
        self.show_modelled();
    }

    /// Removes the modelled elements selected (and the connections that join them). False when
    /// none was selected.
    fn delete_modelled(&mut self) -> bool {
        let picked = self.selected_modelled();
        if picked.is_empty() {
            return false;
        }
        for id in picked {
            self.modeller.model.remove(id);
        }
        if self.modeller.edit.as_ref().is_some_and(|e| self.modeller.model.get(e.element).is_none()) {
            self.modeller.edit = None;
        }
        self.show_modelled();
        true
    }

    /// Shows the modelled elements again after a change: their viewer model takes the place of
    /// the one shown before, and the scene is put together again without moving the camera.
    fn show_modelled_impl(&mut self) {
        let mut steps = crate::frame_log::steps("a change of the model");
        // an element added while an option is edited goes into it
        self.options_take_new();
        self.modeller.touched = true;
        self.issue_pile_numbers();
        // the openings made for a door or a window go with it
        self.modeller.model.fit_voids();
        // and the names of the systems with those as they are now
        self.find_systems();
        steps.done("before");
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let made = viewer_layers_kept(&self.modeller.model, &levels, &self.library, &mut self.modeller.kept);
        steps.done("layers");
        // what is kept of the unchanged elements is what making them all again gives
        if suite_app::testing::active() {
            let whole = viewer_layers(&self.modeller.model, &levels, &self.library);
            let same = |a: &Layer, b: &Layer| a.name == b.name && a.hidden == b.hidden && a.color == b.color && a.positions == b.positions && a.normals == b.normals && a.colors == b.colors && a.indices == b.indices && a.elements == b.elements;
            let layers = |of: &ViewerLayers| of.layers.iter().flat_map(|l| l.layers().cloned()).collect::<Vec<_>>();
            let (a, b) = (layers(&whole), layers(&made));
            assert!(a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| same(a, b)) && whole.props == made.props && whole.parts == made.parts && whole.assemblies == made.assemblies && whole.bars == made.bars && whole.symbolised == made.symbolised, "the model shown after a change is not the model made anew");
        }
        let built = self.built_project(made, &levels);
        steps.done("project");
        let built = Arc::new(built);
        self.modeller.join_geometry = Default::default();
        let before = self.modeller.shown.replace(built.id);
        if self.models.is_empty() {
            if let Some(m) = self.model.clone().filter(|m| Some(m.id) != before) {
                self.models.push(ModelEntry::new(m, 0));
            }
        }
        match before.and_then(|id| self.models.iter().position(|e| e.model.id == id)) {
            Some(k) => {
                let old = std::mem::replace(&mut self.models[k], ModelEntry::new(built, 0));
                // its layers keep their switches by name; new ones show
                let switched: std::collections::HashMap<&str, bool> = old.model.layers.iter().map(|l| l.name.as_str()).zip(old.layer_visibility.iter().copied()).collect();
                let entry = &mut self.models[k];
                entry.visible = old.visible;
                for (layer, shown) in entry.model.layers.iter().zip(entry.layer_visibility.iter_mut()) {
                    if let Some(&s) = switched.get(layer.name.as_str()) {
                        *shown = s;
                    }
                }
            }
            None => self.models.push(ModelEntry::new(built, 0)),
        }
        self.recompose_modelled();
        steps.done("scene");
        self.follow_dimensions();
        steps.done("dimensions");
        self.list_piles();
        self.list_caps();
        steps.done("piles");
        self.list_bars();
        steps.done("bars");
        self.list_bolts();
        steps.done("bolts");
        self.list_planks();
        steps.done("planks");
        self.list_own_schedules();
        steps.done("own schedules");
        // (after the schedules: a table on a sheet says what they list)
        self.tag_plans();
        steps.done("tags");
    }

    /// Reuse authored meshes when only the geometry in an imported layer changed.
    fn recompose_modelled(&mut self) {
        let mut first = 0;
        for entry in &mut self.models {
            entry.layers = first..first + entry.model.layers.len();
            first = entry.layers.end;
        }
        let scene = if self.models.len() == 1 {
            self.models[0].model.clone()
        } else {
            let sources: Vec<Arc<Model>> = self.models.iter().map(|e| e.model.clone()).collect();
            let moves: Vec<_> = self.models.iter().map(|e| e.placed.moved).collect();
            let turns: Vec<_> = self.models.iter().map(|e| e.placed.turned).collect();
            let mut combined = Model::combine_edited(&sources, &moves, &turns, &self.model_labels(), &mut self.modeller.kept.properties);
            // a project that took over an opened file's walls is an IFCX document of its own
            if let Some(file) = &self.modeller.project_file {
                combined.path = file.clone();
                combined.format = "IFCX".into();
            }
            Arc::new(combined)
        };
        self.replace_scene(scene);
    }

    /// Puts `model` in the place of the scene shown, keeping the camera, the views and the
    /// document: what follows the scene's layers and ids is built again.
    fn replace_scene(&mut self, model: Arc<Model>) {
        let previous = self.model.replace(model.clone());
        self.visible = model.layers.iter().map(|l| !l.hidden).collect();
        self.restore_model_visibility();
        self.sel.clear();
        self.selected = None;
        self.selection.clear();
        // (made at the first look, not again for every ray)
        self.pick_index = Some((model.id, Arc::default()));
        self.hover_scene = None;
        self.measure.forget_edges();
        self.cuts.clear();
        self.cut_epoch += 1;
        let reuse = previous.as_deref().zip(self.explode_index.as_deref());
        self.explode_index = Some(Arc::new(crate::explode::ExplodeIndex::rebuild(&model, reuse)));
        self.refresh_surface_patterns();
        self.update_explode();
        if let Some(b) = self.world_bounds() {
            self.camera.scene_radius = self.camera.scene_radius.max(b.radius());
        }
    }

    /// The viewer model of the modelled project, its elements' layers being `made`: with its
    /// spaces, grid lines, library, drawing standard, house style, names of spaces and design
    /// options, as its file holds them.
    fn built_project(&mut self, made: ViewerLayers, levels: &[(String, String)]) -> Model {
        let ViewerLayers { mut layers, mut props, parts, assemblies, bars, symbolised } = made;
        // the spaces its walls close in stand beside its elements, on a layer of their own
        layers.extend(spaces::space_layer(&self.spaces(), levels).map(|l| Model::ready(l, &mut props)));
        let mut built = Model::of_ready(PathBuf::from("model.ifcx"), "IFCX", layers, props);
        // the phases, for a film of the building
        if !self.document.phases().is_empty() {
            built.project.phases = self.document.phases().to_vec();
            built.project.phasing.elements = self.modeller.model.iter().map(|e| (e.id.0, self.document.phase_of(&e.phase))).collect();
        }
        for &id in built.props.keys().filter(|&&id| self.modeller.model.get(ElementId(id)).is_some()) {
            let path = self.modeller.authored_paths.entry(id).or_insert_with(|| {
                use std::hash::{BuildHasher, RandomState};
                crate::document::uuid(&format!("element/{id}/{}", RandomState::new().hash_one(id)))
            });
            built.project.authored_paths.insert(id, path.clone());
        }
        if self.models.iter().all(|m| Some(m.model.id)==self.modeller.shown || m.model.project.components.is_empty()) {
            built.project.components = self.modeller.components.clone();
        }
        for e in self.modeller.model.iter() {
            if let Some(local) = e.source.as_ref().and_then(|s| s.get("localId")).and_then(|id|id.parse().ok()) {
                built.project.source_ids.insert(e.id.0, local);
            }
        }
        built.project.grids = self.modelled_grid_lines();
        // the project's library goes into its file: materials and types, those taken from a file too;
        // a material with a hatch of its own in the hatch catalogue is cut with it. Made again
        // when the library changed, not with every change of the model
        let (types, cut_patterns, part_materials) = self.modeller.kept.of_library.get_or_insert_with(|| (bim_library::ifcx::nodes(&self.library), crate::hatching::library_patterns(&self.library), crate::hatching::part_materials(&self.library))).clone();
        built.project.types = types;
        built.project.cut_patterns = cut_patterns;
        // an element of several materials is cut a face per part, each hatched as its material
        built.project.parts = parts;
        // a framed system is an assembly per prefab unit
        built.project.assemblies = assemblies;
        built.project.bars = bars;
        built.project.symbolised = symbolised;
        built.project.part_materials = part_materials;
        // and its drawing standard: the kinds of drawing and their settings, a node each
        built.project.types.extend(bim_library::drawing::nodes(&self.standard));
        // and the house style it follows
        built.project.types.push(bim_library::house::node(&self.house));
        // and the names given to its spaces
        if !self.modeller.rooms.is_empty() {
            built.project.types.push(serde_json::json!({ "path": "openaec-rooms", "attributes": { crate::export::ifcx::ROOMS: self.modeller.rooms } }));
        }
        // and the numberings kept with it
        if !self.modeller.model.numberings().is_empty() {
            built.project.types.push(serde_json::json!({ "path": "openaec-numberings", "attributes": { crate::export::ifcx::NUMBERINGS: self.modeller.model.numberings() } }));
        }
        // and what is said of its systems of building services
        if !self.modeller.model.named_systems().is_empty() {
            built.project.types.push(serde_json::json!({ "path": "openaec-systems", "attributes": { crate::export::ifcx::SYSTEMS: self.modeller.model.named_systems() } }));
        }
        // and its groups and assemblies
        if !self.modeller.model.groups().is_empty() {
            built.project.types.push(serde_json::json!({ "path": "openaec-groups", "attributes": { crate::export::ifcx::GROUPS: self.modeller.model.groups() } }));
        }
        // and its design options and variants
        built.project.types.extend(self.options_node_of_file());
        // a variant's own file is what its tab is named after
        if let Some(file) = self.modeller.file.as_ref().or(self.modeller.options_ui.viewed.as_ref()) {
            built.path = file.clone();
        }
        built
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

/// What `tool` places from its first point `a` to its last `b` (scene coordinates), on a work
/// plane at height `z` with a storey of `storey` above it, with the type and sizes `s` (types
/// from `library`). A wall's `a` and `b` are its axis ends, already on its location line.
/// The profile of a run of a building service: a duct of 1 mm sheet `width` × `depth`, a round
/// duct (`round`) or a pipe of diameter `width` (a pipe's wall a twentieth of it, at least 1 mm),
/// a cable tray `width` wide with sides `depth` high, of 2 mm sheet, open above.
pub fn service_profile(kind: bim_core::LinearKind, round: bool, width: f64, depth: f64, wall: Option<f64>) -> ProfileDef {
    let mm = |v: f64| format!("{}", (v * 1000.0).round());
    match kind {
        bim_core::LinearKind::Pipe | bim_core::LinearKind::Duct if kind.is_round(round) => {
            let t = wall.unwrap_or_else(|| if kind == bim_core::LinearKind::Pipe { (width / 20.0).max(0.001) } else { 0.001 });
            ProfileDef::Catalogue { designation: format!("Ø{}", mm(width)), shape: bim_library::ProfileShape::Chs { d: width, t } }
        }
        bim_core::LinearKind::CableTray => {
            let (w, h, t) = (width / 2.0, depth, wall.unwrap_or(0.002));
            let outer = vec![DVec2::new(-w, -h / 2.0), DVec2::new(w, -h / 2.0), DVec2::new(w, h / 2.0), DVec2::new(w - t, h / 2.0), DVec2::new(w - t, -h / 2.0 + t), DVec2::new(-w + t, -h / 2.0 + t), DVec2::new(-w + t, h / 2.0), DVec2::new(-w, h / 2.0)];
            ProfileDef::Polygon { outer, holes: Vec::new() }
        }
        _ => ProfileDef::Catalogue { designation: format!("{}×{}", mm(width), mm(depth)), shape: bim_library::ProfileShape::Rhs { h: depth, b: width, t: wall.unwrap_or(0.001), r_out: 0.0, r_in: 0.0 } },
    }
}

/// [`service_profile`] of a run of service type `series`: one whose section is a flat oval has its
/// round ends, which the kind and `round` do not say.
pub(crate) fn run_profile(series: Option<&bim_library::service::ServiceType>, kind: bim_core::LinearKind, round: bool, width: f64, depth: f64, wall: Option<f64>) -> ProfileDef {
    let mut profile = service_profile(kind, round, width, depth, wall);
    if let (Some(bim_library::service::Section::Oval), ProfileDef::Catalogue { shape: shape @ bim_library::ProfileShape::Rhs { .. }, .. }) = (series.map(|s| s.section), &mut profile) {
        *shape = bim_library::ProfileShape::flat_oval(width, depth, wall.unwrap_or(0.001));
    }
    profile
}

/// A run of `kind` and `profile` between two points, turned `roll` about its axis: what a riser
/// between two runs and a branch to a connector are, for any kind that has them
/// (`LinearKind::has_risers`).
/// The way (in plan) a level run of `kind` goes that has an end where upright run `run` starts or
/// ends; `but` is not looked at (the run itself, when it is in the model).
pub(crate) fn level_run_at(model: &bim_core::Model, kind: bim_core::LinearKind, run: &LinearDef, but: Option<ElementId>) -> Option<DVec2> {
    model.iter().filter(|e| e.linear_kind() == Some(kind) && Some(e.id) != but).find_map(|e| {
        let Shape::Linear(l) = e.shape_in_project(&model.grid) else { return None };
        let flat = (l.end - l.start).truncate().try_normalize()?;
        [l.start, l.end].into_iter().any(|end| end.distance(run.start) < 1e-3 || end.distance(run.end) < 1e-3).then_some(flat)
    })
}

/// The roll of an upright run of a service that meets a level one running along `flat` (in plan):
/// across that run lies the upright one's own x, by its roll (see `linear_axes`). `up`: its axis
/// points up.
pub(crate) fn upright_roll(flat: DVec2, up: bool) -> f64 {
    let across = DVec2::new(-flat.y, flat.x);
    if up { across.y.atan2(across.x) } else { (-across.y).atan2(across.x) }
}

pub(crate) fn vertical_run(kind: bim_core::LinearKind, from: DVec3, to: DVec3, profile: ProfileDef, roll: f64) -> Shape {
    Shape::Linear(LinearDef { start: from, end: to, profile, roll, role: kind.service_role() })
}

/// Where the top of a slab the Slab tool makes lies, on a work plane at height `z` with a storey of
/// `storey` above it: a floor lies at the level, a roof on top of the storey (the walls' top, up to
/// the next level), each raised by the height typed in the strip.
pub(crate) fn slab_top(z: f64, storey: f64, s: &Settings) -> f64 {
    z + s.offset + if s.role == bim_core::SlabRole::Roof { storey } else { 0.0 }
}

pub(crate) fn tool_shape(tool: ModelTool, a: DVec3, b: DVec3, z: f64, storey: f64, s: &Settings, library: &bim_library::Library) -> Shape {
    // up to the next level, unless a height was typed
    let up_to = |base: f64| s.height.unwrap_or(z + storey - base);
    // a steel profile by its designation, else a linear type of the library, named as the library
    // names it and whole without it
    let typed = |id: &str| {
        let t = library.linear_type(id)?;
        let designation = library.linear_name(id, bim_library::Lang::En).unwrap_or_else(|| id.to_string());
        Some(ProfileDef::Catalogue { designation, shape: t.profile.clone() })
    };
    let profile = || s.kind.as_deref().and_then(|id| ProfileDef::steel(id).or_else(|| typed(id))).unwrap_or(ProfileDef::Rectangle { width: s.width, height: s.depth });
    // a type of one layer is as thick as was typed: the type of that material and thickness (the
    // library's own, else one added to it when the element is: see `add_element_served`)
    let build_up = |id: &Option<String>, role: bim_library::Role| {
        let of = library.buildup(id.as_deref()?)?;
        match &of.layers[..] {
            [layer] if (layer.thickness - s.width).abs() > 1e-6 && s.width > 0.0 => {
                let own = crate::app::common::own_buildups::one_layer(library, role, &layer.material, s.width);
                let cavity = library.material(&layer.material).is_some_and(|m| m.hatch == bim_library::HatchKind::Air);
                Some(bim_core::BuildUpDef { id: own.id, layers: vec![bim_core::LayerDef { material: layer.material.clone(), thickness: s.width, cavity }] })
            }
            _ => bim_core::BuildUpDef::from_library(library, &of.id),
        }
    };
    match tool {
        // an opening tool places none of its own (see `openings`): an object stands for it
        ModelTool::Appliance => Shape::Point(PointDef { at: a + DVec3::Z * s.offset, rotation: 0.0, size: DVec3::new(s.width, s.depth.max(0.01), s.height.unwrap_or(OBJECT.z)), opening: None, mirrored: false, role: s.appliance }),
        // (a cast-in item is placed on a face by its own tool, see `openings`; this is its size)
        ModelTool::CastIn | ModelTool::Recess => Shape::Point(PointDef { at: a, rotation: 0.0, size: DVec3::new(s.width, s.depth.max(0.01), s.height.unwrap_or(s.cast_in.usual().z)), opening: None, mirrored: false, role: bim_core::PointRole::CastIn }),
        ModelTool::Point | ModelTool::Door | ModelTool::Window | ModelTool::Void => {
            Shape::Point(PointDef { at: a + DVec3::Z * s.offset, rotation: 0.0, size: DVec3::new(s.width, s.depth.max(0.01), s.height.unwrap_or(OBJECT.z)), opening: None, mirrored: false, role: Default::default() })
        }
        // one linear element, whatever the kind: the kind says how the clicks become its axis
        // (`reference`) and what profile it has; nothing else differs between placing a column,
        // a beam and a run of a service
        ModelTool::Linear(kind) => {
            let profile = if kind.is_service() {
                let series = s.kind.as_deref().and_then(|id| library.service_type(id));
                let wall = series.and_then(|series| series.sizes.iter().find(|size| (size.width - s.width).abs() < 1e-6 && ((size.height - s.depth).abs() < 1e-6 || kind.is_round(s.round)))).map(|size| size.wall);
                run_profile(series, kind, s.round, s.width, s.depth, wall)
            } else {
                profile()
            };
            // what stands is placed turned about its axis, in degrees
            let roll = if reference(kind).plumb() { s.sill.to_radians() } else { 0.0 };
            let (start, end) = match reference(kind) {
                Reference::Stands => {
                    let base = z + s.offset;
                    (a.truncate().extend(base), a.truncate().extend(base + up_to(base)))
                }
                // (drawn from its tip up, as a column is)
                Reference::Hangs => {
                    let head = z + s.offset;
                    (a.truncate().extend(head - s.height.unwrap_or(crate::app::kinds::modeller::base::PILE.1)), a.truncate().extend(head))
                }
                // its top lies at the top of the storey, or at the height typed above its level;
                // its rise takes its end up from there (a rafter, a brace) or down
                Reference::Top => {
                    let half = profile.profile().map_or(s.depth / 2.0, |p| p.outer().iter().map(|q| q.y).fold(0.0, f64::max));
                    let up = DVec3::Z * (z + s.height.unwrap_or(storey) - half - a.z);
                    (a + up, b + up + DVec3::Z * s.offset)
                }
                // its rise takes its end up (a slope; a riser when both clicks are one point) and
                // a kind that falls drops as it runs: 1 in `sill`
                Reference::Centre => {
                    let up = DVec3::Z * (z + s.height.unwrap_or(SERVICE_HEIGHT) - s.level_on.above_axis(&profile) - a.z);
                    let fall = if kind.takes_fall() && s.sill > 0.0 { a.truncate().distance(b.truncate()) / s.sill } else { 0.0 };
                    (a + up, b + up + DVec3::Z * (s.offset - fall))
                }
            };
            Shape::Linear(LinearDef { start, end, profile, roll, role: kind.service_role() })
        }
        ModelTool::Wall => {
            let base = z + s.offset;
            let wall = PlanarDef { form: PlanarForm::Wall { start: a.truncate(), end: b.truncate(), base, height: up_to(base) }, thickness: s.width, openings: Vec::new(), build_up: None };
            Shape::Planar(wall.with_build_up(build_up(&s.kind, bim_library::Role::Wall)))
        }
        ModelTool::Stair => {
            let base = z + s.offset;
            let height = up_to(base);
            let risers = stair_risers(s, height);
            // with a going given the stair is as long as its treads make it, along the way clicked;
            // with none it runs from click to click
            let (from, to) = (a.truncate(), b.truncate());
            if s.spiral {
                // round the first point, its foot the way of the second: as far round as its
                // treads make it on the middle of their length, or once round with no going
                let way = (to - from).try_normalize().unwrap_or(DVec2::X);
                let walked = SPIRAL_EYE + s.width / 2.0;
                let turn = if s.depth > 0.0 { s.depth * (risers - 1) as f64 / walked } else { std::f64::consts::TAU };
                let shape = bim_core::StairShape::Spiral { centre: from, foot: from + way * (SPIRAL_EYE + s.width), width: s.width, turn: if s.mirrored { -turn } else { turn } };
                return Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, height, risers, shape, railing: s.railing }, thickness: STAIR_WAIST, openings: Vec::new(), build_up: None });
            }
            let end = match (to - from).try_normalize() {
                Some(way) if s.depth > 0.0 => from + way * (s.depth * (risers - 1) as f64),
                _ => to,
            };
            let shape = bim_core::StairShape::Run { path: vec![from, end], width: s.width, winders: s.winders };
            Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, height, risers, shape, railing: s.railing }, thickness: STAIR_WAIST, openings: Vec::new(), build_up: None })
        }
        ModelTool::Slab => {
            let (lo, hi) = (a.truncate().min(b.truncate()), a.truncate().max(b.truncate()));
            // a floor of slabs, its top as high as a slab's; a ceiling of tiles hangs as high as its type says
            if let Some(t) = s.kind.as_deref().and_then(|id| library.system_type(id)).filter(|t| t.lying.is_some()) {
                let rectangle = SystemDef { start: lo, end: DVec2::new(hi.x, lo.y), base: slab_top(z, storey, s) + t.lying.filter(|_| s.role == bim_core::SlabRole::Ceiling).unwrap_or(0.0), height: hi.y - lo.y, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
                if let Some(laid) = rectangle.laid(t) {
                    return Shape::System(laid);
                }
            }
            let outline = vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
            // a roof of a building system: laid level here, its sketch gives its planes their pitch
            if let Some(t) = crate::placement::roof_system(library, s) {
                let level = SystemDef { start: lo, end: outline[1], base: slab_top(z, storey, s), height: hi.y - lo.y, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
                if let Some(laid) = level.laid(t) {
                    return Shape::System(laid);
                }
            }
            let slab = PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: slab_top(z, storey, s), bulges: Vec::new(), role: s.role, slope: None }, thickness: s.width, openings: Vec::new(), build_up: None };
            Shape::Planar(slab.with_build_up(build_up(&s.kind, crate::placement::slab_role(s.role))))
        }
        ModelTool::System => {
            let base = z + s.offset;
            let generic = SystemDef {
                start: a.truncate(),
                end: b.truncate(),
                base,
                height: up_to(base),
                spacing: SYSTEM_SPACING,
                member: SYSTEM_MEMBER,
                panel: SYSTEM_PANEL,
                system_type: None,
                openings: Vec::new(),
                breaks: Vec::new(),
                outline: Vec::new(), grid: None,
                division: None, pitch: 0.0,
            };
            // a lying type (a floor, a ceiling) is laid in the rectangle between the two clicks, as a
            // slab is: its line along the rectangle's near side, its width to the far one, its top
            // at the height its type lies above the level
            if let Some((t, above)) = s.kind.as_deref().and_then(|id| library.system_type(id)).and_then(|t| Some((t, t.lying?))) {
                let (lo, hi) = (a.truncate().min(b.truncate()), a.truncate().max(b.truncate()));
                let rectangle = SystemDef { start: lo, end: DVec2::new(hi.x, lo.y), base: base + above, height: hi.y - lo.y, pitch: t.pitch.unwrap_or(0.0).to_radians(), ..generic.clone() };
                if let Some(laid) = rectangle.laid(t) {
                    return Shape::System(laid);
                }
            }
            let typed = s.kind.as_deref().and_then(|id| generic.clone().typed_from(library, id));
            Shape::System(typed.unwrap_or(generic))
        }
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

/// The colour of what belongs to a service (sRGB): supply warm or fresh, return and waste dull.
fn service_colour(service: bim_core::Service) -> [f32; 3] {
    use bim_core::Service as S;
    match service {
        S::SupplyAir => [0.30, 0.58, 0.90],
        S::ReturnAir => [0.80, 0.50, 0.72],
        S::ExhaustAir => [0.56, 0.70, 0.36],
        S::HeatingSupply => [0.86, 0.26, 0.22],
        S::HeatingReturn => [0.24, 0.36, 0.72],
        S::ColdWater => [0.30, 0.74, 0.86],
        S::HotWater => [0.94, 0.52, 0.20],
        S::Waste => [0.52, 0.42, 0.32],
        S::RainWater => [0.28, 0.62, 0.58],
        S::Gas => [0.92, 0.82, 0.24],
        S::FireWater => [0.80, 0.16, 0.14],
        S::Power => [0.88, 0.72, 0.28],
        S::Data => [0.58, 0.46, 0.80],
    }
}

/// The colour of a layer of modelled elements, by IFC class (sRGB).
fn class_colour(class: &str) -> [f32; 3] {
    match class {
        "IfcWall" => [0.86, 0.84, 0.80],
        "IfcSlab" => [0.70, 0.70, 0.72],
        "IfcRoof" => [0.66, 0.42, 0.36],
        "IfcCovering" => [0.93, 0.93, 0.90],
        "IfcColumn" | "IfcBeam" => [0.55, 0.62, 0.72],
        "IfcMember" => [0.45, 0.47, 0.52],
        "IfcPlate" => [0.62, 0.80, 0.92],
        "IfcCurtainWall" => [0.62, 0.80, 0.92],
        "IfcDoor" => [0.72, 0.55, 0.38],
        "IfcWindow" => [0.95, 0.95, 0.93],
        "IfcOpeningElement" => [0.90, 0.78, 0.45],
        "IfcDuctSegment" | "IfcDuctFitting" => [0.45, 0.68, 0.86],
        "IfcPipeSegment" | "IfcPipeFitting" => [0.36, 0.66, 0.42],
        "IfcCableCarrierSegment" | "IfcCableCarrierFitting" => [0.88, 0.72, 0.28],
        // a stair as concrete is
        "IfcStair" => [0.74, 0.74, 0.72],
        "IfcSpaceHeater" | "IfcSanitaryTerminal" => [0.94, 0.94, 0.95],
        // steel cast into concrete
        "IfcDiscreteAccessory" => [0.52, 0.55, 0.60],
        "IfcBoiler" | "IfcPump" | "IfcFan" | "IfcUnitaryEquipment" | "IfcTank" | "IfcValve" | "IfcFlowMeter" | "IfcFireSuppressionTerminal" | "IfcDamper" | "IfcDuctSilencer" | "IfcElectricDistributionBoard" => [0.72, 0.74, 0.78],
        "IfcAirTerminal" | "IfcOutlet" | "IfcLightFixture" => [0.90, 0.90, 0.86],
        _ => [0.90, 0.60, 0.30],
    }
}

/// Between the class of an element and the class of the parts it shows on a layer of their own:
/// the Layers tab lists those under the class, which switches them together.
const SUB_LAYER: &str = crate::app::LAYER_GROUP;

/// The viewer model of modelled elements: one layer per IFC class, every element's parts as its
/// triangles (each part in the colour of its own class: a curtain wall's members and panels), its
/// definition as its properties. A refused element shows nothing.
/// `levels` names the levels by path.
/// A part of a layered element has the colour of its layer's material in `library`.
pub fn viewer_model(model: &bim_core::Model, levels: &[(String, String)], library: &bim_library::Library) -> Model {
    let ViewerLayers { layers, props, parts, assemblies, bars, symbolised } = viewer_layers(model, levels, library);
    let mut built = Model::of_ready(PathBuf::from("model.ifcx"), "IFCX", layers, props);
    built.project.symbolised = symbolised;
    built.project.parts = parts;
    built.project.assemblies = assemblies;
    built.project.bars = bars;
    built.project.part_materials = crate::hatching::part_materials(library);
    built.project.cut_patterns = crate::hatching::library_patterns(library);
    built
}

/// The layers of the model shown: one per class, each element with its properties; and the
/// parts of the elements that are of several materials (see `ProjectData::parts`): the layer,
/// the first index and the index count of each part, and its material in the library's order.
/// And the assemblies of the framed systems (see `ProjectData::assemblies`): the parts of such
/// a system are drawn assembly by assembly. And the runs of reinforcing bars (see
/// `ProjectData::bars`).
#[derive(Default)]
pub struct ViewerLayers {
    pub layers: Vec<crate::model::Ready>,
    /// The properties of the elements.
    pub props: std::collections::HashMap<u64, String>,
    pub parts: Vec<(usize, u32, u32, u32)>,
    pub assemblies: Vec<crate::model::Assembly>,
    pub bars: Vec<(usize, u32, u32)>,
    pub symbolised: Vec<(usize, u32, u32)>,
}

fn viewer_layers(model: &bim_core::Model, levels: &[(String, String)], library: &bim_library::Library) -> ViewerLayers {
    viewer_layers_kept(model, levels, library, &mut Kept::default())
}

pub use crate::app::kinds::modeller::base::Shown;

pub use crate::app::kinds::modeller::base::Kept;

/// How many elements must be made again before they are divided over threads: a change of one or
/// a few is made at once.
const MANY: usize = 32;

/// Makes what the elements of `model` show that `shown` does not have yet, on several threads
/// where there are many. The browser has one thread: there they are made as they are asked for.
fn make_missing(model: &bim_core::Model, levels: &[(String, String)], library: &bim_library::Library, shown: &mut std::collections::HashMap<ElementId, Option<Arc<Vec<Shown>>>>) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    let missing: Vec<&Element> = model.iter().filter(|e| !shown.contains_key(&e.id)).collect();
    // (a core is left for the window and one for the rest of the computer)
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(2)).clamp(1, 16);
    if missing.len() < MANY || threads < 2 {
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let made: Vec<Vec<(ElementId, Option<Arc<Vec<Shown>>>)>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut made = Vec::new();
                    while let Some(element) = missing.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        made.push((element.id, shown_element(model, element, levels, library).map(Arc::new)));
                    }
                    made
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    shown.extend(made.into_iter().flatten());
}

/// The members whose linear type has another code or says another thing for a delivery in `now`
/// than it had in `before`; `None` when
/// the libraries differ in more than their linear types.
fn recoded_members(model: &bim_core::Model, before: &bim_library::Library, now: &bim_library::Library) -> Option<Vec<ElementId>> {
    let but_for = bim_library::Library { linear_types: now.linear_types.clone(), ..before.clone() };
    if but_for != *now {
        return None;
    }
    let mut same: std::collections::HashMap<String, bool> = Default::default();
    let changed = |e: &&Element| match &e.shape {
        Shape::Linear(l) => !*same.entry(l.profile.name()).or_insert_with(|| {
            let of = |library| linear_type_of(e, library).map(|t| (t.nlsfb(), t.material.clone(), t.delivery_properties()));
            of(before) == of(now)
        }),
        _ => false,
    };
    Some(model.iter().filter(changed).map(|e| e.id).collect())
}

/// As `viewer_layers`, making again only what changed since `kept` was made, and keeping what
/// is shown now in it.
#[allow(clippy::type_complexity)]
fn viewer_layers_kept(model: &bim_core::Model, levels: &[(String, String)], library: &bim_library::Library, kept: &mut Kept) -> ViewerLayers {
    let same = kept.levels == levels && kept.library.as_ref() == Some(library);
    // of a linear type an element shows its code alone (its profile is the element's own): while
    // one is typed at, only the members whose code it changes are made again
    let recoded = kept.library.as_ref().filter(|_| !same && kept.levels == levels).and_then(|before| recoded_members(model, before, library));
    let (touched, mut said) = kept.model.as_ref().filter(|_| same || recoded.is_some()).and_then(|before| model.touched_and_said_since(before)).map_or((None, Default::default()), |(touched, said)| (Some(touched), said));
    // the prefab units of a framed system carry its name: that is made again
    let units = |id: &ElementId| kept.shown.get(id).and_then(|s| s.as_ref()).is_none_or(|pieces| pieces.iter().any(|p| !p.assemblies.is_empty()));
    let touched = touched.map(|mut touched| {
        touched.extend(said.iter().filter(|id| units(id)));
        touched
    });
    said.retain(|id| !units(id));
    match &touched {
        Some(touched) => kept.shown.retain(|id, _| !touched.contains(id) && model.get(*id).is_some()),
        None => kept.shown.clear(),
    }
    for id in recoded.iter().flatten() {
        kept.shown.remove(id);
    }
    // what is of a system whose colour changed, or that came into one with a colour or left it
    if let Some(before) = kept.model.as_ref().filter(|before| before.named_systems() != model.named_systems()) {
        let colour = |model: &bim_core::Model, id: ElementId| model.named_system_of(id).and_then(|s| s.colour);
        kept.shown.retain(|id, _| colour(before, *id) == colour(model, *id));
    }
    // a zone's properties count its piles and a pile's name its zone: what depends on a zone that
    // changed or went, or on a pile that came or went, is made again with it
    let zones: Vec<ElementId> = model.iter().filter(|e| e.is_zone()).map(|e| e.id).collect();
    kept.shown.retain(|id, _| !zones.contains(id));
    let gone: Vec<ElementId> = kept.model.as_ref().map(|before| before.iter().filter(|e| e.is_zone() && model.get(e.id).is_none()).map(|e| e.id).collect()).unwrap_or_default();
    let redo: Vec<ElementId> = zones.iter().chain(&gone).filter(|z| gone.contains(z) || touched.as_ref().is_some_and(|t| t.contains(z))).flat_map(|z| model.piles_of_zone(*z)).map(|(pile, _)| pile).collect();
    kept.shown.retain(|id, _| !redo.contains(id));
    // of what only something else is said, the solids stay as they are
    let Kept { shown, said: words, .. } = &mut *kept;
    words.retain(|id, _| shown.contains_key(id));
    for id in said {
        let (Some(e), Some(first)) = (model.get(id), shown.get(&id).and_then(|s| s.as_ref()?.first())) else { continue };
        let now = said_anew(model, e, words.get(&id).unwrap_or(&first.props));
        words.insert(id, now);
    }
    if !same {
        kept.levels = levels.to_vec();
        kept.library = Some(library.clone());
        kept.of_library = None;
    }
    kept.model = Some(model.clone());
    // those not kept are made on several threads at once; the order they come in below is that of
    // the model whichever was ready first
    // (what a connection does is asked for by each of its members: worked out once for them all)
    let joins = model.keep_joins();
    make_missing(model, levels, library, &mut kept.shown);
    // with all of them made it is of no more use, and gives its memory back
    let _joins = model.iter().any(|e| !kept.shown.contains_key(&e.id)).then_some(joins);
    let has_rebar_areas = model.iter().any(|e| !e.reinforcement_areas.is_empty());
    // what goes on each layer, in the order of the model. The bars elements carry in their
    // concrete are on a layer of their own for each kind of element, and loose bars on the last:
    // so the bars go on and off apart from the concrete, and a change to a beam's bars leaves
    // those of the piles and the walls as they are
    type Pieces = Vec<(ElementId, Arc<Vec<Shown>>, usize)>;
    let mut plan: Vec<(&'static str, Option<&'static str>, Pieces)> = Vec::new();
    let mut of_bars: Vec<(&'static str, Pieces)> = Vec::new();
    let mut loose: Pieces = Vec::new();
    let mut props: std::collections::HashMap<u64, String> = Default::default();
    for element in model.iter() {
        let shown = kept.shown.entry(element.id).or_insert_with(|| shown_element(model, element, levels, library).map(Arc::new));
        let Some(pieces) = shown else { continue };
        for (i, piece) in pieces.iter().enumerate() {
            let on = if piece.class == bim_core::reinforcement::BAR_CLASS && element.class() == piece.class {
                &mut loose
            } else if piece.class == bim_core::reinforcement::BAR_CLASS {
                let k = of_bars.iter().position(|p| p.0 == element.class()).unwrap_or_else(|| {
                    of_bars.push((element.class(), Vec::new()));
                    of_bars.len() - 1
                });
                &mut of_bars[k].1
            } else {
                let k = plan.iter().position(|p| (p.0, p.1) == (piece.class, piece.part)).unwrap_or_else(|| {
                    plan.push((piece.class, piece.part, Vec::new()));
                    plan.len() - 1
                });
                &mut plan[k].2
            };
            on.push((element.id, pieces.clone(), i));
            if !piece.props.is_empty() {
                props.insert(element.id.0, kept.said.get(&element.id).unwrap_or(&piece.props).clone());
            }
        }
    }
    let carried = !of_bars.is_empty();
    plan.extend(of_bars.into_iter().map(|(class, of)| (class, Some(bim_core::reinforcement::BAR_CLASS), of)));
    if !loose.is_empty() {
        plan.push((bim_core::reinforcement::BAR_CLASS, None, loose));
    }
    let mut before = std::mem::take(&mut kept.layers);
    type Coming<'a> = Box<dyn FnOnce() -> crate::app::kinds::modeller::base::KeptLayer + Send + 'a>;
    let coming: Vec<Coming<'_>> = plan
        .into_iter()
        .map(|(class, part, of)| -> Coming<'_> {
            let name = part.map_or_else(|| class.to_string(), |part| format!("{class}{SUB_LAYER}{part}"));
            // loose bars alone start switched off, as before
            let hidden = class == bim_core::reinforcement::BAR_CLASS && !has_rebar_areas && !carried;
            match before.iter().position(|l| l.is_of(&name, hidden, &of)) {
                Some(same) => {
                    let same = before.swap_remove(same);
                    Box::new(move || same)
                }
                None => Box::new(move || layer_of(name, class_colour(part.unwrap_or(class)), hidden, of)),
            }
        })
        .collect();
    kept.layers = at_once(coming);
    let mut made = ViewerLayers { props, ..Default::default() };
    for (k, l) in kept.layers.iter().enumerate() {
        made.layers.push(l.ready.clone());
        made.parts.extend(l.parts.iter().map(|&(first, count, material)| (k, first, count, material)));
        made.assemblies.extend(l.assemblies.iter().map(|a| crate::model::Assembly { layer: k, ..a.clone() }));
        made.bars.extend(l.bars.iter().map(|&(first, count)| (k, first, count)));
        made.symbolised.extend(l.symbolised.iter().map(|&(first, count)| (k, first, count)));
    }
    made.parts.sort_unstable();
    made.assemblies.sort_by_key(|a| (a.layer, a.first));
    made.bars.sort_unstable();
    made.symbolised.sort_unstable();
    made
}

/// What each of `work` gives, in its order: each on a thread of its own where there are several
/// (the browser has one).
fn at_once<T: Send>(work: Vec<Box<dyn FnOnce() -> T + Send + '_>>) -> Vec<T> {
    if cfg!(target_arch = "wasm32") || work.len() < 2 {
        return work.into_iter().map(|w| w()).collect();
    }
    std::thread::scope(|scope| {
        let under_way: Vec<_> = work.into_iter().map(|w| scope.spawn(w)).collect();
        under_way.into_iter().map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}

/// The pieces `of` put together in one layer.
fn layer_of(name: String, color: [f32; 3], hidden: bool, of: Vec<(ElementId, Arc<Vec<Shown>>, usize)>) -> crate::app::kinds::modeller::base::KeptLayer {
    let mut layer = Layer { name: name.clone(), color, hidden, ..Layer::default() };
    let sum = |n: fn(&Shown) -> usize| of.iter().map(|(_, pieces, i)| n(&pieces[*i])).sum::<usize>();
    layer.positions.reserve_exact(sum(|s| s.positions.len()));
    layer.normals.reserve_exact(sum(|s| s.normals.len()));
    layer.indices.reserve_exact(sum(|s| s.indices.len()));
    let mut colours = Vec::with_capacity(sum(|s| s.colours.len()));
    let (mut parts, mut assemblies, mut bars, mut symbolised) = (Vec::new(), Vec::new(), Vec::<(u32, u32)>::new(), Vec::new());
    for (id, pieces, i) in &of {
        let shown = &pieces[*i];
        let first = layer.indices.len() as u32;
        let base = (layer.positions.len() / 3) as u32;
        layer.positions.extend_from_slice(&shown.positions);
        layer.normals.extend_from_slice(&shown.normals);
        colours.extend_from_slice(&shown.colours);
        layer.indices.extend(shown.indices.iter().map(|i| i + base));
        parts.extend(shown.parts.iter().map(|&(part_first, count, material)| (first + part_first, count, material)));
        for &(bar_first, count) in &shown.bars {
            match bars.last_mut() {
                Some(run) if run.0 + run.1 == base + bar_first => run.1 += count,
                _ => bars.push((base + bar_first, count)),
            }
        }
        for &(from, count) in &shown.inside {
            match layer.inside.last_mut() {
                Some(run) if run.0 + run.1 == first + from => run.1 += count,
                _ => layer.inside.push((first + from, count)),
            }
        }
        symbolised.extend(shown.symbol.map(|(symbol_first, count)| (base + symbol_first, count)));
        assemblies.extend(shown.assemblies.iter().map(|a| crate::model::Assembly { first: first + a.first, ..a.clone() }));
        layer.elements.push((id.0, first, shown.indices.len() as u32));
    }
    layer.colors = Some(colours);
    let ready = Model::ready(layer, &mut Default::default());
    crate::app::kinds::modeller::base::KeptLayer { name, hidden, of, ready, parts, assemblies, bars, symbolised }
}

/// How a straight round bar shows: six sides that take the light as a round one does, a third of
/// the vertices its solid has or less, as a building has bars by the hundred thousand. `None`
/// for a solid that is no such bar.
fn bar_mesh(solid: &bim_core::Solid) -> Option<Mesh> {
    let n = solid.positions.len() / 2;
    if n < 12 || solid.positions.len() % 2 != 0 || solid.faces.len() != n + 2 || solid.faces.iter().any(|f| f.rings.len() != 1) {
        return None;
    }
    // a prism has the corners of its start and its end by turns
    let corners = |end: usize| solid.positions.iter().skip(end).step_by(2);
    let middles = [0, 1].map(|end| corners(end).sum::<DVec3>() / n as f64);
    let along = (middles[1] - middles[0]).try_normalize()?;
    let out = solid.positions[0] - middles[0];
    let radius = out.length();
    let round = (0..2).all(|end| corners(end).all(|p| {
        let out = *p - middles[end];
        (out.length() - radius).abs() < 1e-3 * radius && out.dot(along).abs() < 1e-3 * radius
    }));
    if !round {
        return None;
    }
    let ends = middles.map(|m| (0..6).map(|i| m + glam::DQuat::from_axis_angle(along, f64::from(i) * std::f64::consts::FRAC_PI_3) * out).collect::<Vec<_>>());
    let mut mesh = Mesh::default();
    for end in 0..2 {
        mesh.positions.extend(&ends[end]);
        mesh.normals.extend(ends[end].iter().map(|p| (*p - middles[end]) / radius));
    }
    for i in 0..6u32 {
        let j = (i + 1) % 6;
        mesh.indices.extend([i, j, j + 6, i, j + 6, i + 6]);
    }
    for (end, normal) in [(0, -along), (1, along)] {
        let first = mesh.positions.len() as u32;
        mesh.positions.extend(&ends[end]);
        mesh.normals.extend([normal; 6]);
        for i in 1..5 {
            mesh.indices.extend(if end == 0 { [first, first + i + 1, first + i] } else { [first, first + i, first + i + 1] });
        }
    }
    Some(mesh)
}

#[cfg(test)]
mod bar_tests {
    use super::*;
    use bim_core::solid::Axes;
    use bim_core::Profile;

    #[test]
    fn a_round_bar_shows_with_six_sides_and_any_other_solid_as_it_is() {
        let along = Axes::new(DVec3::new(1.0, 2.0, 3.0), DVec3::Y, DVec3::X).unwrap();
        let bar = bim_core::Solid::extrude(&Profile::circle(0.016).unwrap(), &along, 4.0).unwrap();
        let mesh = bar_mesh(&bar).unwrap();
        assert_eq!((mesh.positions.len(), mesh.indices.len() / 3), (24, 20));
        let whole = Mesh::of(&bar).unwrap();
        assert!(whole.positions.len() >= 72);
        // it lies where the bar lies, and every face looks outwards
        for p in &mesh.positions {
            assert!(((p.x - 1.0).abs() < 1e-9 || (p.x - 5.0).abs() < 1e-9) && ((p.y - 2.0).hypot(p.z - 3.0) - 0.008).abs() < 1e-9);
        }
        for t in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
            assert!((b - a).cross(c - a).dot(mesh.normals[t[0] as usize]) > 0.0);
        }
        let block = bim_core::Solid::extrude(&Profile::rectangle(0.1, 0.2).unwrap(), &along, 1.0).unwrap();
        assert!(bar_mesh(&block).is_none());
    }
}

/// What `element` shows; `None` for one without a body (a connection without parts, one that
/// cannot be made).
fn shown_element(model: &bim_core::Model, element: &Element, levels: &[(String, String)], library: &bim_library::Library) -> Option<Vec<Shown>> {
    // the colour the user gave the system of building services it is of
    let of_system = model.named_system_of(element.id).and_then(|s| s.colour).map(|c| c.map(|v| f32::from(v) / 255.0));
    let grid = model.grid;
    let mut parts = model.evaluate(element.id).ok()?;
    if parts.is_empty() {
        return None;
    }
    let planks = structure::floor_planks(model, library, element, &parts);
    // a framed system: its parts in the order of its prefab units, and where each unit ends
    let units = bim_core::system::assemblies(model, element, &parts).unwrap_or_default();
    let mut ends: Vec<usize> = Vec::with_capacity(units.len());
    if !units.is_empty() && units.iter().map(|u| u.parts.len()).sum::<usize>() == parts.len() {
        let mut taken: Vec<Option<bim_core::Part>> = parts.into_iter().map(Some).collect();
        parts = Vec::with_capacity(taken.len());
        for u in &units {
            parts.extend(u.parts.iter().filter_map(|&i| taken[i].take()));
            ends.push(parts.len());
        }
    }
    let empty = |class: &'static str, part: Option<&'static str>| Shown { class, part, positions: Vec::new(), normals: Vec::new(), colours: Vec::new(), indices: Vec::new(), parts: Vec::new(), bars: Vec::new(), inside: Vec::new(), symbol: None, assemblies: Vec::new(), planks: Vec::new(), bolts: Vec::new(), rows: Vec::new(), props: String::new(), volume: 0.0 };
    // (a frame's studs and boards are one wall: only a curtain wall has mullions and panels)
    let system = matches!(&element.shape, Shape::System(s) if s.group() == bim_library::SystemGroup::CurtainWall && s.system_type.as_ref().is_none_or(|t| {
        t.framing.is_none() && t.layers.is_empty() && t.pattern == bim_library::system::Pattern::Stack
    }));
    let mut pieces: Vec<Shown> = Vec::new();
    // of each piece, where the prefab unit under way begins in it
    let mut unit_firsts: Vec<u32> = Vec::new();
    let mut unit = 0;
    let mut from = 0;
    // of several materials: each part is told from the others where it is cut
    // (its reinforcing bars are no part of that: no drawing cuts them)
    let bar = |p: &bim_core::Part| p.class == bim_core::reinforcement::BAR_CLASS;
    let several = parts.iter().filter(|p| !bar(p)).filter_map(|p| p.material.as_deref()).collect::<std::collections::HashSet<_>>().len() > 1;
    let filling = match &element.shape {
        Shape::Point(p) if p.opening.is_some_and(|k| k != bim_core::OpeningKind::Void) && parts.len() > 1 => Some(parts.len() - 1),
        _ => None,
    };
    // a column or a beam of a type: of what the type is made of
    let linear = linear_type_of(element, library);
    // (one with bars in it is of concrete, whatever its profile is called; a pile keeps the
    // colour piles are told by)
    let own = linear.map(|t| t.material.as_str()).or((element.reinforcement.is_some() && element.class() != "IfcPile").then_some("concrete")).and_then(|key| library.material(key));
    let finishes = bim_core::paint::Finishes::of(element, &parts);
    for (n, part) in parts.iter().enumerate() {
        let Some(mesh) = bar(part).then(|| bar_mesh(&part.solid)).flatten().or_else(|| Mesh::of(&part.solid).ok()) else { continue };
        let on = if bar(part) { (bim_core::reinforcement::BAR_CLASS, None) } else { (element.class(), system.then_some(part.class)) };
        let at = pieces.iter().position(|s| (s.class, s.part) == on).unwrap_or_else(|| {
            pieces.push(empty(on.0, on.1));
            unit_firsts.push(0);
            pieces.len() - 1
        });
        let shown = &mut pieces[at];
        let part_first = shown.indices.len() as u32;
        // tile-local f64 to the scene's f32, through the tile origin in f64
        let origin = grid.origin(part.tile);
        let base = (shown.positions.len() / 3) as u32;
        if part.class == bim_core::reinforcement::BAR_CLASS && element.class() != bim_core::reinforcement::BAR_CLASS {
            shown.bars.push((base, mesh.positions.len() as u32));
        }
        // what fills a door or a window (the last of its solids, see `opening_solids`)
        if filling == Some(n) {
            shown.symbol = Some((base, mesh.positions.len() as u32));
        }
        let material = match part.material.as_deref() {
            Some(key) => library.material(key),
            None => own.filter(|_| part.class == element.class()),
        };
        // of a service: in its colour, so the systems are told apart
        let plain = of_system.unwrap_or_else(|| element.service.map_or_else(|| class_colour(part.class), service_colour));
        let colour = material.map_or_else(|| plain.map(|c| (c * 255.0).round() as u8), |m| m.colour);
        let bare = [colour[0], colour[1], colour[2], 255];
        match &finishes {
            None => shown.colours.extend(std::iter::repeat_n(bare, mesh.positions.len())),
            Some(finishes) => {
                // a face at a time: its corners follow each other
                let mut last: Option<(DVec3, f64, [u8; 4])> = None;
                for (p, n) in mesh.positions.iter().zip(&mesh.normals) {
                    let away = p.dot(*n);
                    let colour = match last {
                        Some((normal, at, colour)) if normal == *n && (at - away).abs() < 1e-6 => colour,
                        _ => finishes.at(*p, *n).and_then(|(_, key)| library.material(key)).map_or(bare, |m| [m.colour[0], m.colour[1], m.colour[2], 255]),
                    };
                    last = Some((*n, away, colour));
                    shown.colours.push(colour);
                }
            }
        }
        for (p, n) in mesh.positions.iter().zip(&mesh.normals) {
            shown.positions.extend((origin + *p).as_vec3().to_array());
            shown.normals.extend(n.as_vec3().to_array());
        }
        shown.indices.extend(mesh.indices.iter().map(|i| i + base));
        if let Some(material) = part.material.as_deref().filter(|_| several && !bar(part)).and_then(|key| library.materials.iter().position(|m| m.key == key)) {
            shown.parts.push((part_first, shown.indices.len() as u32 - part_first, material as u32));
        }
        // the last part of a prefab unit: what each piece has of it
        while ends.get(unit).is_some_and(|&to| to <= n + 1) {
            let (u, to) = (&units[unit], ends[unit]);
            for (shown, first) in pieces.iter_mut().zip(&mut unit_firsts) {
                let end = shown.indices.len() as u32;
                if end > *first {
                    shown.assemblies.push(crate::model::Assembly { layer: 0, first: *first, count: end - *first, element: element.id.0, number: u.number as u32, of: units.len() as u32, mark: u.mark(element), length: u.length(), parts: (to - from) as u32 });
                }
                *first = end;
            }
            (from, unit) = (to, unit + 1);
        }
    }
    let level = element.level.as_deref().and_then(|path| levels.iter().find(|(p, _)| p == path)).map(|(_, name)| name.as_str());
    // the element's own layer first: its properties are told there
    pieces.sort_by_key(|s| s.class == bim_core::reinforcement::BAR_CLASS);
    let (concrete, bars): (Vec<_>, Vec<_>) = pieces.iter_mut().partition(|s| s.class != bim_core::reinforcement::BAR_CLASS);
    if !concrete.is_empty() {
        let around: Vec<embedded::Body> = concrete.iter().map(|s| (&s.positions[..], &s.indices[..])).collect();
        for piece in bars {
            piece.inside = embedded::inside(&piece.positions, &piece.indices, &piece.bars, &around);
        }
    }
    let first = pieces.first_mut()?;
    let bolts = model.bolts(element.id);
    (first.planks, first.props) = (planks, properties(model, element, &parts, &bolts, level, linear, library));
    first.bolts = bolts;
    if bim_core::model::Volumed::of(element).is_some() {
        first.volume = parts.iter().map(|p| p.solid.volume()).sum();
    }
    first.rows = crate::element_props::bars_of(model, element).and_then(Result::ok).unwrap_or_default();
    Some(pieces)
}

/// A member's type in the library, found by the name its profile has; none for what is no member
/// or of no such type.
fn linear_type_of<'a>(e: &Element, library: &'a bim_library::Library) -> Option<&'a bim_library::LinearType> {
    let Shape::Linear(l) = &e.shape else { return None };
    let name = l.profile.name();
    library.linear_types.iter().find(|t| library.linear_name(&t.id, bim_library::Lang::En).as_deref() == Some(name.as_str()))
}

/// The NL-SfB code of an element: of its build-up, its linear type (found by the name its
/// profile has) or its system type as the library has it; of a type the library lacks, the
/// rule's for its layers. None for what has no type.
fn nlsfb_of(e: &Element, linear: Option<&bim_library::LinearType>, library: &bim_library::Library) -> Option<String> {
    match &e.shape {
        Shape::Planar(p) => {
            let b = p.build_up.as_ref()?;
            let role = match p.form {
                PlanarForm::Wall { .. } => bim_library::Role::Wall,
                _ => library.buildup(&b.id).map_or(bim_library::Role::Floor, |of| of.role),
            };
            let of = library.buildup(&b.id).cloned().unwrap_or_else(|| bim_library::BuildUp::new(&b.id, role, b.layers.iter().map(|l| bim_library::Layer::new(&l.material, l.thickness)).collect()));
            Some(of.nlsfb(&library.materials))
        }
        Shape::Linear(_) => linear.map(|t| t.nlsfb()),
        Shape::System(s) => library.system_type(&s.system_type.as_ref()?.id).map(|t| t.nlsfb()),
        _ => None,
    }
}

/// The strength class of an element: its own, else those of the materials its type is made of,
/// each once, in the order of its layers. None where no material names one.
pub(crate) fn grade_of(e: &Element, linear: Option<&bim_library::LinearType>, library: &bim_library::Library) -> Option<String> {
    if let Some(grade) = e.grade.as_ref().filter(|grade| !grade.trim().is_empty()) {
        return Some(grade.clone());
    }
    let materials: Vec<&str> = match &e.shape {
        Shape::Planar(p) => p.build_up.as_ref()?.layers.iter().map(|l| l.material.as_str()).collect(),
        Shape::Linear(_) => vec![linear?.material.as_str()],
        _ => return None,
    };
    let mut grades: Vec<&str> = Vec::new();
    for grade in materials.into_iter().filter_map(|key| library.material(key)?.grade.as_deref()).map(str::trim) {
        if !grade.is_empty() && !grades.contains(&grade) {
            grades.push(grade);
        }
    }
    (!grades.is_empty()).then(|| grades.join(", "))
}

/// Whether an element is external and its fire rating, by the names IFC has for them, as its
/// type in the library says; nothing for an element without a type of the library, or of a kind
/// IFC has no such property for (a pile, a run of the services). A fire rating nobody filled in
/// is left out. Whether it bears is not among them: that is told of a system alone, as it says
/// what a structural plan draws.
fn delivery_of(e: &Element, linear: Option<&bim_library::LinearType>, library: &bim_library::Library) -> Vec<(&'static str, String)> {
    use bim_library::profile::LinearRole as Role;
    let asked = match &e.shape {
        Shape::Planar(p) => p.build_up.as_ref().and_then(|b| library.buildup(&b.id)).map(|b| b.delivery_properties(&library.materials)),
        Shape::Linear(_) => linear.filter(|t| matches!(t.role, Role::Column | Role::Beam | Role::Member | Role::Mullion)).map(|t| t.delivery_properties()),
        Shape::System(s) => s.system_type.as_ref().and_then(|t| library.system_type(&t.id)).map(|t| t.delivery_properties()),
        Shape::Point(_) => e.object_type.as_deref().and_then(|id| library.object_type(id)).map(|o| o.delivery_properties()),
        _ => None,
    };
    let said = |value: serde_json::Value| value.as_str().map_or_else(|| value.to_string(), str::to_string);
    asked.unwrap_or_default().into_iter().filter(|(key, _)| *key != "LoadBearing").map(|(key, value)| (key, said(value))).collect()
}

/// The properties of an element as its pane shows them, from the model as it is now.
pub(crate) fn told(model: &bim_core::Model, e: &Element, level: Option<&str>, library: &bim_library::Library) -> Vec<(String, String)> {
    let parts = model.evaluate(e.id).unwrap_or_default();
    let json = properties(model, e, &parts, &[], level, linear_type_of(e, library), library);
    let props: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&json).unwrap_or_default();
    props.into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_string()))).collect()
}

/// What an IFCX file keeps of element `e` and gives back: its definition, and those of the
/// connections it is the primary member of (a connection has no body, so no node of its own).
fn definitions(model: &bim_core::Model, e: &Element) -> String {
    let joints = model.connections_of(e.id).filter(|c| matches!(&c.shape, Shape::Connection(j) if j.primary == e.id));
    let definitions: Vec<&Element> = std::iter::once(e).chain(joints).collect();
    serde_json::to_string(&definitions).unwrap_or_default()
}

/// The properties `was` of element `e` with its name, its mark and its definition as they are now.
fn said_anew(model: &bim_core::Model, e: &Element, was: &str) -> String {
    let mut props: serde_json::Map<String, serde_json::Value> = serde_json::from_str(was).unwrap_or_default();
    props.insert("Name".into(), e.name.clone().into());
    props.insert(crate::export::ifcx::DEFINITION.into(), definitions(model, e).into());
    match &e.mark {
        Some(mark) => { props.insert("Mark".into(), mark.clone().into()); }
        None => { props.remove("Mark"); }
    }
    serde_json::Value::Object(props).to_string()
}

/// An element's properties as a flat JSON object.
fn properties(model: &bim_core::Model, e: &Element, parts: &[bim_core::Part], bolts: &[bim_library::bolt::Bolt], level: Option<&str>, linear: Option<&bim_library::LinearType>, library: &bim_library::Library) -> String {
    let grid = model.grid;
    let m = |v: f64| format!("{v:.3} m");
    let mut props = serde_json::Map::new();
    let mut put = |k: &str, v: String| {
        props.insert(k.into(), serde_json::Value::String(v));
    };
    put("Name", e.name.clone());
    put("class", e.class().into());
    put("Base element", e.base().name().into());
    put("Tile", format!("{}, {}", e.tile.x, e.tile.y));
    let linked = matches!(e.studio.as_deref(),Some(bim_core::studio::StudioDesign::Assembly{..}));
    if linked {
        put("Editor",if matches!(e.shape, Shape::Point(_)) { "Open Frame Studio" } else { "Open Stair Studio" }.into());
        put("Parts",parts.len().to_string());
    }
    put("id", e.id.0.to_string());
    if let Some(source) = &e.source {
        for k in ["SourceDocument","SourceElementId","SourceTypeId","SourceFrame","family","category","materials"] {
            if let Some(v) = source.get(k) { put(k, v.clone()); }
        }
        if let Some(v) = source.get("type") { put("SourceType", v.clone()); }
        if let Shape::Linear(axis) = &e.shape { put("type", axis.profile.name()); }
    }
    if let Some(level) = level {
        put("level", level.into());
    }
    // the service it is of, and the kind of system that is in IFC
    if let Some(key) = &e.service_type { put("Service type", key.clone()); }
    if let Some(key) = &e.object_type { put("Object type", key.clone()); }
    if let Some(service) = e.service {
        put("Service", service.name().into());
        put("System type", service.ifc_system().into());
    }
    if let Some(flow) = e.flow { put("Flow", format!("{flow} m³/h")); }
    put(crate::export::ifcx::DEFINITION, definitions(model, e));
    for (key, value) in bim_core::pile::properties(model, e) { put(key, value); }
    if let Some(mark) = &e.mark { put("Mark", mark.clone()); }
    for (key, value) in circuits::properties(model, e).into_iter().chain(falls::properties(e)).chain(massing::properties(model, e)).chain(paint::properties(e, parts, library)) { put(key, value); }
    if let Some(phase) = &e.phase.made { put("PhaseMade", phase.clone()); }
    if let Some(phase) = &e.phase.gone { put("PhaseDemolished", phase.clone()); }
    // (first: what the element says by itself goes over a property of that name)
    for (key, value) in e.facts.iter().filter(|(key, value)| !key.trim().is_empty() && !value.trim().is_empty()) { put(key.trim(), value.clone()); }
    if !bolts.is_empty() {
        let (rows, l) = (structure::tables::bolt_rows(std::iter::once((e.id.0, bolts)), openaec_ui::Language::English), ";");
        let told = |k: usize| rows.iter().filter(|r| !r.1.is_empty()).map(|r| r.0[k].as_str()).collect::<Vec<_>>().join(l);
        put("Bolts", rows.iter().filter(|r| !r.1.is_empty()).map(|(c, _)| format!("{} × {} {}", c[0], c[1], c[2])).collect::<Vec<_>>().join("; "));
        for (key, k) in [("BoltStandard", 3), ("Nuts", 4), ("Washers", 5)] {
            put(key, told(k));
        }
    }
    match e.shape_in_project(&grid) {
        Shape::Point(p) => {
            put("Size", format!("{} × {} × {}", m(p.size.x), m(p.size.y), m(p.size.z)));
        }
        Shape::Linear(l) => {
            put("Profile", l.profile.name());
            let span = l.end.distance(l.start);
            put("Length", m(e.hairpin_leg().map_or(span, |leg| 2.0 * leg + std::f64::consts::PI * span / 2.0)));
            if let Some(r) = &e.reinforcement {
                put("Reinforcement", crate::element_props::bars_text(r));
            }
        }
        Shape::Planar(p) => {
            put("Thickness", m(p.total_thickness()));
            for area in &e.bar_areas {
                put("Area reinforcement", format!("{}: {}", area.name, crate::bar_areas::area_text(area, "bottom", "top")));
            }
            if let Some(n) = &e.nets {
                put("Reinforcement", crate::element_props::nets_text(n, !model.openings_of(e.id).is_empty(), "bottom", "top"));
                let cover = n.covers(&e.covers());
                put("Cover", crate::element_props::cover_text(&cover, ["top", "bottom", "sides"]));
            }
            if let Some(b) = &p.build_up {
                // property values are data, in English as an IFC file's
                put("Type", library.name(&b.id, bim_library::Lang::En).unwrap_or_else(|| b.id.clone()));
                let layer = |l: &bim_core::LayerDef| format!("{} {}", library.material(&l.material).map_or(l.material.as_str(), |m| m.name(bim_library::Lang::En)), bim_library::millimetres(l.thickness, bim_library::Lang::En));
                put("Layers", b.layers.iter().map(layer).collect::<Vec<_>>().join(", "));
            }
            if let PlanarForm::Wall { start, end, height, .. } = p.form {
                put("Length", m((end - start).length()));
                put("Height", m(height));
            }
            // a stair: its steps, how high each is and, where they are all one depth, its going
            if let PlanarForm::Stair { height, risers, shape, .. } = &p.form {
                if !linked {
                    put("Height", m(*height));
                    put("Risers", risers.to_string());
                    put("Riser height", format!("{} mm", bim_library::millimetres(height / *risers as f64, bim_library::Lang::En)));
                    if let bim_core::StairShape::Spiral { centre, foot, width, turn } = shape {
                        put("PredefinedType", "SPIRAL_STAIR".into());
                        put("Width", m(*width));
                        put("Turn", format!("{}°", (turn.abs().to_degrees() * 10.0).round() / 10.0));
                        let walked = turn.abs() * (centre.distance(*foot) - width / 2.0);
                        put("Going", format!("{} mm", bim_library::millimetres(walked / (*risers).max(2).saturating_sub(1) as f64, bim_library::Lang::En)));
                    }
                    if let bim_core::StairShape::Run { path, width, .. } = shape {
                        put("Width", m(*width));
                        if let ([a, b], true) = (&path[..], *risers > 1) {
                            put("Going", format!("{} mm", bim_library::millimetres(a.distance(*b) / (*risers - 1) as f64, bim_library::Lang::En)));
                        }
                    }
                }
            }
        }
        Shape::System(s) => {
            put("Length", m((s.end - s.start).length()));
            put("Height", m(s.height));
            put("Thickness", m(s.thickness()));
            put("Parts", parts.len().to_string());
            put("Building system", s.group().name(bim_library::Lang::En).into());
            let predefined = s.group().ifc_type().1;
            if predefined != "NOTDEFINED" {
                put("PredefinedType", predefined.into());
            }
            // the prefab units it is made of, by their marks
            let units = bim_core::system::assemblies(model, e, parts).unwrap_or_default();
            if !units.is_empty() {
                put("Assemblies", units.iter().map(|u| u.mark(e)).collect::<Vec<_>>().join(", "));
            }
            if let Some(t) = &s.system_type {
                put("Type", library.system_name(&t.id, bim_library::Lang::En).unwrap_or_else(|| t.id.clone()));
                // its group says whether it carries, and so whether a structural plan draws it
                put("LoadBearing", s.group().carries().to_string());
            }
        }
        Shape::Connection(c) => {
            // how it joins its members has one vocabulary (a butt, a mitre, a fitting); the plates
            // and the rest are named here
            let kind = c.kind.meeting().map(|m| m.english()).unwrap_or(match c.kind {
                ConnectionKind::Cut => "Cut",
                ConnectionKind::EndPlate(_) => "End plate",
                ConnectionKind::FinPlate(_) => "Fin plate",
                ConnectionKind::Splice(_) => "Splice",
                ConnectionKind::BasePlate(_) => "Base plate",
                ConnectionKind::Gusset(_) => "Gusset plate",
                ConnectionKind::Joint(j) => j.form.names().1,
                _ => "Apart",
            });
            put("Kind", kind.into());
            match c.fixity() {
                Some(bim_core::Fixity::Pinned) => put("Fixity", "Pinned".into()),
                Some(bim_core::Fixity::Rigid) => put("Fixity", "Rigid".into()),
                Some(bim_core::Fixity::SemiRigid) => put("Fixity", "SemiRigid".into()),
                None => {}
            }
            if let Some(k) = c.stiffness.filter(|_| c.fixity().is_some()) {
                put("RotationalStiffness", format!("{k} kNm/rad"));
            }
            put("Primary", c.primary.0.to_string());
            put("Secondary", c.secondary.0.to_string());
        }
    }
    if let Some(grade) = grade_of(e, linear, library) {
        put("Grade", grade);
    }
    // what a delivery asks of it, as its type in the library says
    for (key, value) in delivery_of(e, linear, library) {
        put(key, value);
    }
    // its NL-SfB code: that of its type in the library, else the rule's for what it is
    if let Some(code) = nlsfb_of(e, linear, library) {
        put(crate::export::ifc::NLSFB, code);
    }
    // what it is made of, when it is of one material: the cut of it takes that material's hatch
    // (the bars in it apart: concrete with bars is concrete)
    let body = || parts.iter().filter(|p| p.class != bim_core::reinforcement::BAR_CLASS);
    if let Some(key) = body().next().and_then(|p| p.material.as_deref()).filter(|key| body().all(|p| p.material.as_deref() == Some(key))) {
        put("Material", library.material(key).map_or(key, |m| m.name(bim_library::Lang::En)).to_string());
    } else if e.reinforcement.is_some() || e.nets.is_some() {
        // of no material told, with bars in it: reinforced concrete, and cut as concrete
        put("Material", "Reinforced concrete".into());
    } else if let Some(m) = linear.and_then(|t| library.material(&t.material)) {
        put("Material", m.name(bim_library::Lang::En).to_string());
    }
    // what is round in it (a round column, a bowed slab edge) measured on its true curves, not
    // on the chords it is drawn in
    let volume = bim_core::exact::volume_of(e, parts);
    if volume > 0.0 {
        put("Volume", format!("{volume:.3} m³"));
    }
    serde_json::Value::Object(props).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_core::join::{Bend, Tee, Transition};
    use bim_core::{ConnectionDef, LinearRole};

    #[test]
    fn what_is_done_at_once_comes_back_in_its_order() {
        let work = |n: u64| -> Vec<Box<dyn FnOnce() -> u64 + Send>> {
            (0..n).map(|k| -> Box<dyn FnOnce() -> u64 + Send> {
                Box::new(move || {
                    // the first is ready last
                    std::thread::sleep(std::time::Duration::from_millis(5 * (n - k)));
                    k
                })
            }).collect()
        };
        assert_eq!(at_once(work(6)), [0, 1, 2, 3, 4, 5]);
        assert_eq!(at_once(work(1)), [0]);
        assert!(at_once(work(0)).is_empty());
    }

    /// The words the exported "Kind" property of a connection holds: data, in English as an IFC
    /// file's, and so the same whatever the interface language.
    #[test]
    fn a_connection_exports_its_kind_under_the_same_words() {
        let model = bim_core::Model::default();
        let library = bim_library::Library::default();
        let kind_of = |kind: ConnectionKind| {
            let shape = Shape::Connection(ConnectionDef::new(kind, ElementId(1), ElementId(2)));
            let element = Element::in_project(&model.grid, "Connection", None, shape);
            let json: serde_json::Value = serde_json::from_str(&properties(&model, &element, &[], &[], None, None, &library)).unwrap();
            json["Kind"].as_str().unwrap().to_string()
        };
        assert_eq!(kind_of(ConnectionKind::Butt), "Butt");
        assert_eq!(kind_of(ConnectionKind::ButtToProfile), "Butt to profile");
        assert_eq!(kind_of(ConnectionKind::Mitre), "Mitre");
        assert_eq!(kind_of(ConnectionKind::Bend(Bend::of(LinearRole::Duct))), "Bend");
        assert_eq!(kind_of(ConnectionKind::Tee(Tee::of(LinearRole::Pipe))), "Tee");
        assert_eq!(kind_of(ConnectionKind::Transition(Transition::of(LinearRole::CableTray))), "Transition");
    }
}
