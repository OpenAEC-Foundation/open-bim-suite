//! Application state, messages and the main window layout:
//! ribbon on top, explorer left, 3D viewport centre, properties and layers right, status bar
//! bottom.


pub use drawings::sheet_export;
pub use common::fields;
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
pub use suite_pointcloud as pointcloud;
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
pub use pointcloud::scan_project;
use common::ifc;
use common::layers;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use suite_validator::panel as collab;
pub use kinds::validator::work_packages;
pub use suite_app::app::{common, drawings, kinds, framing, hooks, message, project, selecting, state, tasks, widgets};
pub use suite_app::app::*;
pub use suite_fm as fm;
pub use suite_docs as docs;
pub use drawings::drawn_edit;
pub use drawings::drawn_props;
use modeller::edit;
pub(crate) use modeller::rebar;
#[cfg(test)]
pub(crate) use modeller::take_over::house as revit_house;
use common::levels;
pub use suite_library::buildups;
pub use suite_library::codes;
pub use suite_library::drawing_sets;
pub use suite_library::view_templates;
pub use suite_library::house;
pub use suite_library::connections;
pub use suite_library::services;
pub use suite_library::objects;
pub use suite_library::online;
pub use suite_library as libraries;
pub use suite_library as library;
pub use suite_library::materials;
pub use suite_library::profiles;
pub use suite_library::standards;
pub use suite_library::systems;
pub use modeller::type_follow;

use drawings::marks;
pub use suite_site as site;
pub use kinds::site::geo::Message as GeoMessage;
pub use kinds::site::gis::Message as GisMessage;
pub use kinds::site::map::{Message as MapMessage, Source as MapSource};
pub use kinds::site::terrain::Message as TerrainMessage;
use common::origin;
pub use common::project_file;
pub use suite_modeller as modeller;
pub use modeller::reinforcement;

// What the tests of this folder reach through `super::*` and `crate::app::`.
#[cfg(test)]
use {common::undo, drawings::paper, site::gis};
#[cfg(test)]
use {crate::explode::UnitOwner, crate::model::{Bounds, Model}, crate::units::{UnitKey, UNIT_HIDDEN, UNIT_SELECTED}, std::path::PathBuf};
use common::schedules;
pub use modeller::transform;
mod viewer;
use common::view_props;
use common::views;
use drawings::views_in_3d;
pub use common::walk;

pub use kinds::docs::base::{DocsMessage, DocsTab};
pub use kinds::library::base::LibrariesMessage;
pub use ifc::{IfcTab, IfcView};
pub use marks::DrawKind;
#[cfg(test)]
pub use edit::{press as edit_press, release as edit_release};
pub use layers::SideTab;
pub use view_props::ViewField;
pub use levels::{ExplorerTab, LevelForm};
pub use views::{DocTab, OpenPlan, ViewSlot};

pub use schedules::{tab_id, tab_schedule, VIEW_3D};

use crate::explode::ExplodeMode;
use crate::export;
use crate::icons;
use crate::loaders;
use crate::measure::format::{AreaUnit, Category, LengthUnit, VolumeUnit, MAX_DECIMALS};
use crate::measure::Tool;
use crate::theme::{srgb3, srgb4, Palette, ThemeKind};
use crate::viewport::camera::ViewPreset;
use crate::viewport::render::{transform_bounds, RenderMode, RenderSettings};
use crate::model::ViewKind;
use crate::section::{PlaneOverlay, SectionBox, SectionEvent, SectionOverlay, SectionPlane};
use crate::selection::Pickable;
use crate::view_cube::{view_from, CubeEvent, CubeOverlay, CubeTarget};
use crate::viewport::{Navigate, Viewport3D};
use glam::{Vec2, Vec3};
use iced::widget::text::Wrapping;
use iced::{Background, Border, Color, Padding};
use openaec_ui::Language;
use iced::alignment::Vertical;
use iced::widget::{
    canvas, center, column, container, row, rule, scrollable, shader, stack, text, Space,
};
use iced::{event, keyboard, window, Center, Element, Fill, Subscription, Task};
use std::sync::Arc;
use web_time::Instant;

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod core_tests;
#[cfg(test)]
pub(crate) mod product_tests;
mod update;
pub mod crew_play;
mod dispatch;
pub mod wiring;
mod view;

#[cfg(test)]
pub(crate) use tests::{test_ui, test_ui_of};

/// The extension traits that carry the methods of `App` outside its core, in one place.
pub mod ext {
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    pub mod pointcloud {
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        pub use crate::app::pointcloud::MeshedExt;
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        pub use crate::app::pointcloud::PointcloudExt;
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        pub use crate::app::pointcloud::PointsExt;
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        pub use crate::app::pointcloud::{BuildingsExt, IndexExt, OrthoExt, PaneExt, RegisterExt, StationsExt};
    }
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub mod validator {
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        pub use crate::collab::rules::ClassificationExt;
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        pub use suite_validator::panel::StateExt;
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        pub use crate::collab::rules::SelectorExt;
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        pub use crate::collab::rules::ClashRuleExt;
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        pub use crate::collab::rules::RuleSetExt;
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        pub use suite_validator::{ClashWordsExt, ClassifyExt, CloudExt, InformExt, ReportsExt, RoomChecksExt, RuleViewsExt, ShapeChecksExt};
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        pub use crate::app::collab::{ClashViewExt, CommandsExt, OptimizerExt, PackagesExt, PackagesExt2, PackagesExt3, ReportJobsExt, RunExt, ValidatorUpdateExt, ValidatorViewExt, ViewpointsExt};
    }
    pub mod modeller {
        pub use crate::app::modeller::sketch::SegmentExt;
        pub use crate::app::modeller::sketch::SketchOfExt;
        pub use crate::app::modeller::{CircuitsExt, EnergyExt, PressureExt, PressureReportExt, PiecesExt, FallsExt, DormersExt, PathsExt, ExcavationExt, MassingExt, PaintExt, TiesExt, PhasesExt, MatchTypeExt, ModelCommandsExt, ConnectorsExt, FloorLoadsExt, GridNameExt, MeshEditExt, PointMoveExt, StretchExt, StairStudioExt, TraceExt, DrawingSetExt, BarAreasExt, DutchCoverExt, ModelKeyExt, ModellerExt, ModellerSnapExt, ModellerAddExt, ModellerShowExt, ModellerExt3, BrowserExt, Cursor3dExt, CurtainExt, CurtainPartsExt, DimRefsExt, LabelsExt, EditExt, ElementPropsExt, ElementRebarExt, ElementJoinExt, JoinEdgeExt, ElementRowsExt, ExchangeExt, ExplorerExt, GizmoExt, NumberingExt, GrabExt, GridsExt, GripsExt, JoinAlikeExt, JoinMarksExt, KeyActionsExt, LevelsExt, OpeningsExt, StoppingExt, BowExt, VoidsExt, PilePropsExt, ZonePropsExt, PlacementExt, PlacementExt2, PlacingExt, RebarExt, ReinforcementExt, SelectExt, ModellerServicesExt, SectionsExt, ShapeHandlesExt, SketchExt, SketchCursorExt, SketchClicksExt, SketchFinishExt, SketchByKindExt, SkirtingExt, SlabHandlesExt, SnapsExt, SpacesExt, StructureExt, StructureExt2, TakeOverExt, TempDimsExt, TopsExt, TopsExt2, TransformExt, TrimExt, TypedLengthExt, TypedMoveExt, TypeFollowExt, TypeSelectExt};
        #[cfg(test)]
        pub use crate::app::modeller::ModellerExt2;
        pub use crate::app::modeller::DesignOptionsExt;
    }
    pub mod fm {
        pub use crate::app::fm::FmExt;
    }
    pub mod docs {
        pub use crate::app::docs::DocsExt;
    }
    pub mod site {
        pub use crate::app::site::{GeoExt, GisExt, MapExt, TerrainExt};
    }
    pub mod top {
        pub use crate::app::update::UpdateExt;
        pub use crate::app::crew_play::CrewExt;
        pub use crate::app::dispatch::DispatchExt;
        pub use crate::app::view::{ComposedExt, ViewExt, PanelsExt, RibbonExt, StatusExt, ViewportExt};
        pub use crate::app::viewer::{MessageViewerExt, ViewerExt};
        pub use crate::remote::{RemoteElementsExt, RemoteExt, RemoteFilesExt, RemotePointerExt, RemoteStateExt, RemoteViewExt};
    }
    pub mod library {
        pub use crate::app::library::{BuildupsExt, CodesExt, ConnectionsExt, DrawingSetsExt, ExplorerTabExt, HouseExt, MaterialsExt, LibraryExt, ObjectsExt, OnlineExt, PricesExt, ProfilesExt, LibraryServicesExt, SetsExt, SolidViewExt, StandardsExt, SystemsExt, ViewTemplatesExt};
    }
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    pub use pointcloud::*;
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub use validator::*;
    pub use modeller::*;
    pub use fm::*;
    pub use docs::*;
    pub use site::*;
    pub use top::*;
    pub use library::*;
}

pub use crate::scene::pick::{face_at, pick_triangle, PickIndex};
#[cfg(test)]
use crate::scene::pick::TRI_BLOCK;
