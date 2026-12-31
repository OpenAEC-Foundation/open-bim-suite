//! Application state, messages and the views and tools every product shares: the core of the
//! application. The products and the top layer (update, dispatch, the window layout) build on it
//! in the crates above.

pub mod kinds;
pub mod common;
use common::caps;
pub mod drawings;
use drawings::export_drawing;
pub use drawings::sheet_export;
pub use common::fields;
use drawings::hatch;
use common::ifc;
use common::ifc_graph;
use common::ifc_cards;
use common::layers;
use drawings::drafts;
pub use drawings::drawn_edit;
pub use drawings::drawn_props;
use common::precut;
use common::levels;
use drawings::marks;
use common::navigation;
pub use kinds::site::geo::Message as GeoMessage;
pub use kinds::site::gis::Message as GisMessage;
pub use kinds::site::map::{Message as MapMessage, Source as MapSource};
pub use kinds::site::terrain::Message as TerrainMessage;
use common::origin;
pub use common::project_file;
use drawings::paper;
use common::schedules;
use common::undo;
use common::view_props;
use common::views;
use drawings::sheets;
use common::structural;
use drawings::underlays;
pub use common::walk;

pub use kinds::docs::base::{DocsMessage, DocsTab};
pub use kinds::library::base::LibrariesMessage;
pub use ifc::{IfcTab, IfcView};
pub use marks::DrawKind;
pub use layers::SideTab;
pub use view_props::ViewField;
pub use levels::{ExplorerTab, LevelForm};
pub use views::{DocTab, OpenPlan, ViewSlot};
pub use common::beside;

pub use schedules::{tab_id, tab_schedule, VIEW_3D};

use crate::document::Document;
use crate::explode::{ExplodeIndex, ExplodeMode, UnitOwner};
use crate::export;
use crate::icons;
use crate::loaders;
use crate::measure::format::{AreaUnit, Category, LengthUnit, VolumeUnit};
use crate::measure::hover::{Hover, Pointer, Screen};
use crate::measure::{MeasureState, Tool};
use crate::model::Model;
use crate::theme::{Palette, ThemeKind};
use crate::viewport::camera::{Camera, ViewPreset};
use crate::viewport::render::{transform_bounds, RenderMode};
use crate::model::{Bounds, ViewKind};
use crate::section::{PlaneMove, SectionBox, SectionEvent, SectionPlane};
use crate::history::History;
use crate::selection::{Pickable, Selection};
use crate::units::{unit_state, UnitKey, UnitKeySet, UNIT_HIDDEN, UNIT_HOVERED, UNIT_SELECTED};
use crate::view_cube::CubeEvent;
use crate::viewport::Navigate;
use glam::{Mat4, Vec2, Vec3};
use iced::widget::text::Wrapping;
use iced::{Background, Border, Color, Shadow};
use openaec_ui::Language;
use iced::widget::{
    column, container, row, rule, scrollable, svg, text, Space,
};
use iced::{keyboard, window, Center, Element, Fill, Font, Length, Task, Theme};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use web_time::Instant;

pub mod framing;
pub mod message;
pub mod preview;
pub mod project;
pub mod selecting;
pub mod state;
pub mod tasks;
pub mod hooks;
pub mod joined;
pub mod type_picture;
pub mod type_follow;
pub mod widgets;

pub use message::*;
pub use state::*;
pub use tasks::*;
pub use widgets::*;

pub use crate::scene::pick::{blocks_ray, face_at, pick_triangle, PickIndex};
