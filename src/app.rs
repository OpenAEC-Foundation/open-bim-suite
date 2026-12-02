//! Application state, messages and the main window layout:
//! ribbon on top, explorer left, 3D viewport centre, properties and layers right, status bar
//! bottom.

// The imports below are the hub the modules of this folder (and their tests) reach through `super::*`.
#![allow(unused_imports)]

use common::caps;
use drawings::export_drawing;
pub use drawings::sheet_export;
pub use common::fields;
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
pub use suite_pointcloud as pointcloud;
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
pub use pointcloud::scan_project;
use drawings::hatch;
use common::ifc;
use common::ifc_graph;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use suite_validator::inform;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use suite_validator::rule_views;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use suite_validator::classify;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use suite_validator::reports;
use common::layers;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use suite_validator::panel as collab;
pub use kinds::validator::work_packages;
pub use suite_app::app::{common, drawings, kinds, framing, hooks, message, project, selecting, state, tasks, widgets};
pub use suite_app::app::*;
pub use suite_fm as fm;
pub use suite_docs as docs;
use drawings::drafts;
pub use drawings::drawn_edit;
pub use drawings::drawn_props;
use modeller::edit;
use drawings::element_drawing;
use modeller::element_props;
pub(crate) use modeller::rebar;
use modeller::grips;
#[cfg(test)]
pub(crate) use modeller::take_over::{across_mesh, house as revit_house};
use common::precut;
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
use common::navigation;
pub use suite_site as site;
use site::gis;
pub use kinds::site::geo::Message as GeoMessage;
pub use kinds::site::gis::Message as GisMessage;
pub use kinds::site::map::{Message as MapMessage, Source as MapSource};
pub use kinds::site::terrain::Message as TerrainMessage;
use common::origin;
pub use common::project_file;
pub use suite_modeller as modeller;
use drawings::paper;
use modeller::placement;
use modeller::placing;
pub use modeller::reinforcement;
use common::schedules;
pub use modeller::transform;
use common::undo;
mod viewer;
use common::view_props;
use common::views;
use drawings::sheets;
use common::structural;
use drawings::underlays;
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

use crate::document::Document;
use crate::explode::{ExplodeIndex, ExplodeMode, UnitOwner};
use crate::export;
use crate::icons;
use crate::loaders;
use crate::measure::format::{AreaUnit, Category, LengthUnit, VolumeUnit, MAX_DECIMALS};
use crate::measure::hover::{Hover, Pointer, Screen};
use crate::measure::{MeasureState, Tool};
use crate::model::Model;
use crate::theme::{srgb3, srgb4, Palette, ThemeKind};
use crate::viewport::camera::{Camera, ViewPreset};
use crate::viewport::render::{transform_bounds, RenderMode, RenderSettings};
use crate::model::{Bounds, ViewKind};
use crate::section::{PlaneMove, PlaneOverlay, SectionBox, SectionEvent, SectionOverlay, SectionPlane};
use crate::history::History;
use crate::selection::{Pickable, Selection};
use crate::units::{unit_state, UnitKey, UnitKeySet, UNIT_HIDDEN, UNIT_SELECTED};
use crate::view_cube::{view_from, CubeEvent, CubeOverlay, CubeTarget};
use crate::viewport::{Navigate, Viewport3D};
use glam::{Mat4, Vec2, Vec3};
use iced::widget::text::Wrapping;
use iced::{Background, Border, Color, Padding, Shadow};
use openaec_ui::Language;
use iced::alignment::Vertical;
use iced::widget::{
    button, canvas, center, column, container, row, rule, scrollable, shader, slider, stack, svg, text, text_input, Space,
};
use iced::{event, keyboard, window, Center, Element, Fill, Font, Length, Subscription, Task, Theme};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use web_time::Instant;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod core_tests;
#[cfg(test)]
mod product_tests;
mod update;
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
        pub use crate::app::collab::{CommandsExt, PackagesExt, PackagesExt2, PackagesExt3, ReportJobsExt, RunExt, ValidatorUpdateExt, ValidatorViewExt, ViewpointsExt};
    }
    pub mod modeller {
        pub use crate::app::modeller::sketch::SegmentExt;
        pub use crate::app::modeller::sketch::SketchOfExt;
        pub use crate::app::modeller::{ModelKeyExt, ModellerExt, ModellerExt3, BrowserExt, Cursor3dExt, CurtainExt, DimRefsExt, EditExt, ElementPropsExt, ExchangeExt, ExplorerExt, GrabExt, GridsExt, GripsExt, JoinMarksExt, KeyActionsExt, LevelsExt, OpeningsExt, PlacementExt, PlacementExt2, PlacingExt, RebarExt, ReinforcementExt, SelectExt, ModellerServicesExt, ShapeHandlesExt, SketchExt, SlabHandlesExt, SnapsExt, SpacesExt, StructureExt, StructureExt2, TakeOverExt, TempDimsExt, TopsExt, TopsExt2, TransformExt, TypedLengthExt, TypedMoveExt, TypeFollowExt};
        #[cfg(test)]
        pub use crate::app::modeller::ModellerExt2;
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
        pub use crate::app::dispatch::DispatchExt;
        pub use crate::app::view::{ComposedExt, ViewExt, PanelsExt, RibbonExt, StatusExt, ViewportExt};
        pub use crate::app::viewer::{MessageViewerExt, ViewerExt};
        pub use crate::remote::RemoteExt;
    }
    pub mod library {
        pub use crate::app::library::{BuildupsExt, CodesExt, ConnectionsExt, DrawingSetsExt, ExplorerTabExt, HouseExt, MaterialsExt, LibraryExt, ObjectsExt, OnlineExt, ProfilesExt, LibraryServicesExt, SolidViewExt, StandardsExt, SystemsExt, ViewTemplatesExt};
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
