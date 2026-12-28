//! The five base elements from which BIM objects are built, as in Open BIM Studio's
//! `elements/` and `pattern/` modules:
//!
//! - **point** ([`PointDef`]): a type placed at one point;
//! - **linear** ([`LinearDef`]): a profile along a line (beam, column, member);
//! - **planar** ([`PlanarDef`]): a wall by its axis or a slab by its outline, with openings;
//! - **system** ([`SystemDef`]): a recipe on a domain that generates members and panels;
//! - **connection** ([`ConnectionDef`]): where two linear elements meet.
//!
//! An element holds its definition only. Its coordinates are f64 metres in the frame of its tile
//! ([`Element::tile`]), the tile that holds its placement origin. Solids are evaluated from the
//! definition ([`crate::Model::evaluate`]).

use crate::profile::{Profile, ProfileDef};
use crate::solid::{Axes, Plane, Solid};
use crate::tile::{TileGrid, TileKey};
use bim_library::meeting::Meeting;
use bim_library::object::TypeConnector;
use crate::{positive, Refusal, LINEAR_TOLERANCE};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

mod roofs;
pub use roofs::*;
mod stairs;
pub use stairs::*;
mod connections;
pub use connections::*;
mod solids;
pub use solids::*;

/// A stable element id: never reused within a model, the key of every reference (ADR-0011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ElementId(pub u64);

/// The five base elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BaseKind {
    Point,
    Linear,
    Planar,
    System,
    Connection,
}

impl BaseKind {
    pub const ALL: [BaseKind; 5] = [BaseKind::Point, BaseKind::Linear, BaseKind::Planar, BaseKind::System, BaseKind::Connection];

    /// Its English name.
    pub fn name(self) -> &'static str {
        match self {
            BaseKind::Point => "Point",
            BaseKind::Linear => "Linear",
            BaseKind::Planar => "Planar",
            BaseKind::System => "System",
            BaseKind::Connection => "Connection",
        }
    }
}

/// A point element: a box of `size` (width along its x, depth, height) standing on `at`, turned
/// `rotation` radians about the vertical. With `opening` it is a door or a window: `at` is the
/// middle of its width at its foot, and it cuts an opening of its width and height in every wall
/// or framed system it stands in (see `Model::standing_openings`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointDef {
    pub at: DVec3,
    #[serde(default)]
    pub rotation: f64,
    pub size: DVec3,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<OpeningKind>,
    /// A door hung the other way: hinged at the end of its width and not at its start. It opens
    /// to the left of the way its width runs either way, so with its rotation a door has each of
    /// its four ways of opening. Of an object or an appliance: its left and its right side have
    /// changed places, and its connectors with them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirrored: bool,
    /// What it is: an object, or a terminal or an appliance of the installations.
    #[serde(default, skip_serializing_if = "PointRole::is_usual")]
    pub role: PointRole,
}

/// What a point element is. The element is the same in every role (a box standing on a point);
/// the role says which IFC class it has: an object of the building, or a terminal or an
/// appliance of its installations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointRole {
    /// Anything else: a proxy.
    #[default]
    Object,
    Radiator,
    Boiler,
    Pump,
    Fan,
    AirHandlingUnit,
    AirTerminal,
    Sanitary,
    Valve,
    /// A meter in a pipe.
    Meter,
    /// A head of a sprinkler installation.
    Sprinkler,
    /// A damper in a duct, one that closes in a fire, and one that takes the noise.
    Damper,
    FireDamper,
    Silencer,
    Tank,
    Outlet,
    Light,
    /// A distribution board: its circuits feed the other appliances (see [`crate::electric`]).
    Board,
    /// A heat pump: it feeds the heating as a boiler does, without gas or a flue.
    HeatPump,
    /// A drain in a floor, over the waste pipe it ends on.
    FloorDrain,
    /// A switch of the light on a wall.
    Switch,
    /// What governs an installation: a thermostat on a wall, a sensor that measures, and the
    /// controller they report to.
    Thermostat,
    Sensor,
    Controller,
    /// A stretch of a railing.
    Railing,
    /// Something cast into a concrete element: see [`crate::cast_in`]. Its [`Element::cast_in`]
    /// says which and where; its class is that of the kind.
    CastIn,
}

impl PointRole {
    /// The roles of the installations: terminals and appliances.
    pub const APPLIANCES: [PointRole; 23] = [
        PointRole::Radiator,
        PointRole::Boiler,
        PointRole::Pump,
        PointRole::Fan,
        PointRole::AirHandlingUnit,
        PointRole::AirTerminal,
        PointRole::Sanitary,
        PointRole::Valve,
        PointRole::Meter,
        PointRole::Sprinkler,
        PointRole::Damper,
        PointRole::FireDamper,
        PointRole::Silencer,
        PointRole::Tank,
        PointRole::Outlet,
        PointRole::Light,
        PointRole::Board,
        PointRole::HeatPump,
        PointRole::FloorDrain,
        PointRole::Switch,
        PointRole::Thermostat,
        PointRole::Sensor,
        PointRole::Controller,
    ];

    /// The role a file leaves out.
    fn is_usual(&self) -> bool {
        *self == PointRole::Object
    }

    /// Whether it is an object of the building, and not of its installations.
    pub fn is_object(&self) -> bool {
        matches!(self, PointRole::Object | PointRole::Railing)
    }

    /// Its IFC class (IFC4.3 names).
    pub fn class(self) -> &'static str {
        match self {
            PointRole::Object => "IfcBuildingElementProxy",
            PointRole::Radiator => "IfcSpaceHeater",
            PointRole::Boiler => "IfcBoiler",
            PointRole::Pump => "IfcPump",
            PointRole::Fan => "IfcFan",
            PointRole::AirHandlingUnit => "IfcUnitaryEquipment",
            PointRole::AirTerminal => "IfcAirTerminal",
            PointRole::Sanitary => "IfcSanitaryTerminal",
            PointRole::Valve => "IfcValve",
            PointRole::Meter => "IfcFlowMeter",
            PointRole::Sprinkler => "IfcFireSuppressionTerminal",
            PointRole::Damper | PointRole::FireDamper => "IfcDamper",
            PointRole::Silencer => "IfcDuctSilencer",
            PointRole::Tank => "IfcTank",
            PointRole::Outlet => "IfcOutlet",
            PointRole::Light => "IfcLightFixture",
            PointRole::Board => "IfcElectricDistributionBoard",
            // (IFC has no class for a heat pump: it is of the one a boiler and a chiller are kinds of)
            PointRole::HeatPump => "IfcEnergyConversionDevice",
            PointRole::FloorDrain => "IfcWasteTerminal",
            PointRole::Switch => "IfcSwitchingDevice",
            PointRole::Thermostat => "IfcUnitaryControlElement",
            PointRole::Sensor => "IfcSensor",
            PointRole::Controller => "IfcController",
            PointRole::Railing => "IfcRailing",
            PointRole::CastIn => "IfcDiscreteAccessory",
        }
    }

    /// What it is among those of its IFC class (the predefined type), where its role says so.
    pub fn predefined(self) -> Option<&'static str> {
        match self {
            PointRole::FireDamper => Some("FIREDAMPER"),
            PointRole::FloorDrain => Some("FLOORWASTE"),
            PointRole::Switch => Some("TOGGLESWITCH"),
            PointRole::Thermostat => Some("THERMOSTAT"),
            PointRole::Railing => Some("BALUSTRADE"),
            _ => None,
        }
    }

    /// The size it usually has (width, depth, height) and how far above its level it stands.
    pub fn usual(self) -> (DVec3, f64) {
        match self {
            PointRole::Object => (DVec3::new(0.6, 0.6, 0.9), 0.0),
            PointRole::Radiator => (DVec3::new(1.0, 0.1, 0.6), 0.15),
            PointRole::Boiler => (DVec3::new(0.45, 0.35, 0.7), 1.2),
            PointRole::Pump => (DVec3::new(0.18, 0.15, 0.18), 1.0),
            PointRole::Fan => (DVec3::new(0.6, 0.6, 0.3), 0.0),
            PointRole::AirHandlingUnit => (DVec3::new(2.0, 1.0, 1.2), 0.0),
            PointRole::AirTerminal => (DVec3::new(0.3, 0.3, 0.1), 2.5),
            PointRole::Sanitary => (DVec3::new(0.4, 0.7, 0.4), 0.0),
            PointRole::Valve => (DVec3::new(0.1, 0.1, 0.15), 1.0),
            PointRole::Meter => (DVec3::new(0.15, 0.1, 0.12), 1.0),
            PointRole::Sprinkler => (DVec3::new(0.06, 0.06, 0.06), 2.6),
            PointRole::Damper => (DVec3::new(0.2, 0.25, 0.25), 2.5),
            PointRole::FireDamper => (DVec3::new(0.3, 0.3, 0.3), 2.5),
            PointRole::Silencer => (DVec3::new(0.9, 0.35, 0.35), 2.5),
            PointRole::Tank => (DVec3::new(0.6, 0.6, 1.5), 0.0),
            PointRole::Outlet => (DVec3::new(0.08, 0.04, 0.08), 0.3),
            PointRole::Light => (DVec3::new(0.3, 0.3, 0.1), 2.5),
            PointRole::Board => (DVec3::new(0.6, 0.2, 0.8), 1.2),
            PointRole::HeatPump => (DVec3::new(1.1, 0.45, 0.9), 0.0),
            // (its grating is level with the floor)
            PointRole::FloorDrain => (DVec3::new(0.15, 0.15, 0.1), -0.1),
            PointRole::Switch => (DVec3::new(0.08, 0.04, 0.08), 1.05),
            PointRole::Thermostat | PointRole::Sensor => (DVec3::new(0.08, 0.03, 0.08), 1.5),
            PointRole::Controller => (DVec3::new(0.3, 0.12, 0.4), 1.3),
            PointRole::Railing => (DVec3::new(2.0, 0.05, 1.0), 0.0),
            PointRole::CastIn => (DVec3::new(0.15, 0.15, 0.01), 0.0),
        }
    }
}

/// What a point element that cuts an opening is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    Door,
    Window,
    /// An opening and nothing in it: see [`crate::void`].
    Void,
}

/// A linear element: `profile` from `start` to `end`, turned `roll` radians about its axis. A
/// horizontal member has its profile's y upwards; a vertical one its profile's x along the
/// project's x.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinearDef {
    pub start: DVec3,
    pub end: DVec3,
    pub profile: ProfileDef,
    #[serde(default)]
    pub roll: f64,
    /// What it is: a member of the structure, or a run of a building service.
    #[serde(default, skip_serializing_if = "LinearRole::is_member")]
    pub role: LinearRole,
}

/// What a linear element is. The element is the same in every role (a profile along a line); the
/// role says which IFC class it has and which fittings join it to another of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinearRole {
    /// A column, a beam or another member: its class follows from the way it runs.
    #[default]
    Member,
    /// A run of air duct.
    Duct,
    /// A run of pipe.
    Pipe,
    /// A run of cable tray.
    CableTray,
}

/// Whether what is of IFC class `class` is of the services of a building: a run, what joins runs,
/// or what stands on them or is fed by them.
pub fn is_service_class(class: &str) -> bool {
    // (what a file can hold and the Modeller makes under a closer class, or not at all)
    const FILES: [&str; 20] = [
        "IfcFlowSegment", "IfcFlowFitting", "IfcFlowTerminal", "IfcFlowController", "IfcFlowMovingDevice", "IfcFlowTreatmentDevice", "IfcFlowStorageDevice", "IfcDistributionFlowElement", "IfcDistributionControlElement",
        "IfcCableSegment", "IfcCableFitting", "IfcJunctionBox", "IfcLamp", "IfcAlarm", "IfcAirTerminalBox", "IfcElectricAppliance", "IfcStackTerminal", "IfcChiller", "IfcCoil", "IfcAudioVisualAppliance",
    ];
    PointRole::APPLIANCES.iter().any(|role| role.class() == class)
        || [LinearKind::Duct, LinearKind::Pipe, LinearKind::CableTray].iter().any(|kind| kind.ifc_class() == class || kind.service_role().fitting_class() == class)
        || FILES.contains(&class)
}

impl LinearRole {
    pub fn is_member(&self) -> bool {
        *self == LinearRole::Member
    }

    /// Whether it is a run of a building service.
    pub fn is_service(self) -> bool {
        self != LinearRole::Member
    }

    /// The IFC class of a fitting between two runs in this role.
    pub fn fitting_class(self) -> &'static str {
        match self {
            LinearRole::Member => "IfcElementAssembly",
            LinearRole::Duct => "IfcDuctFitting",
            LinearRole::Pipe => "IfcPipeFitting",
            LinearRole::CableTray => "IfcCableCarrierFitting",
        }
    }
}

/// What a linear element is: the one option on the one linear element. A beam, a column, a duct,
/// a pipe, a cable tray, a pile and a reinforcing bar are all a profile along a line; this says
/// which of them it is, and with it which parameters it has and what it may be joined to.
///
/// [`Element::linear_kind`] is the only place the kind is read from the fields of an element
/// (`role`, its [`crate::LinearData`] and the axis). Code that has to decide what a
/// linear element may do asks the kind (`takes_grade`, `takes_fall`, ...), never the IFC class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinearKind {
    Beam,
    Column,
    Member,
    Duct,
    Pipe,
    CableTray,
    Pile,
    ReinforcingBar,
    /// A skirting board along the foot of a wall: no part of the structure.
    Skirting,
}

/// What a meeting of two linear elements becomes, per way of meeting (see
/// [`LinearKind::join_rules`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinRules {
    /// Two ends meet at an angle.
    pub end_to_end: Make,
    /// An end meets the side of the other, which runs through.
    pub end_to_side: Make,
    /// Two ends meet in one straight line and their profiles differ; none when it needs nothing.
    pub in_line: Option<Make>,
}

/// What is made of a meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Make {
    /// A mitre between two of one profile, a butt between two that differ.
    MitreOrButt,
    Butt,
    Bend,
    Tee,
    Transition,
}

impl Make {
    /// The connection, for two profiles that are `like` or not, of linear elements stored with
    /// `role` (a fitting carries it).
    pub fn connection(self, like: bool, role: LinearRole) -> ConnectionKind {
        match self {
            Make::MitreOrButt if like => ConnectionKind::Mitre,
            Make::MitreOrButt | Make::Butt => ConnectionKind::Butt,
            Make::Bend => ConnectionKind::Bend(crate::join::Bend::of(role)),
            Make::Tee => ConnectionKind::Tee(crate::join::Tee::of(role)),
            Make::Transition => ConnectionKind::Transition(crate::join::Transition::of(role)),
        }
    }
}

impl LinearKind {
    pub const ALL: [LinearKind; 9] = [
        LinearKind::Beam,
        LinearKind::Column,
        LinearKind::Member,
        LinearKind::Duct,
        LinearKind::Pipe,
        LinearKind::CableTray,
        LinearKind::Pile,
        LinearKind::ReinforcingBar,
        LinearKind::Skirting,
    ];

    /// The kind of a member running along `axis`: a column within 1 degree of the vertical, a
    /// beam within 1 degree of the horizontal, otherwise a member.
    pub fn of_axis(axis: DVec3) -> LinearKind {
        let Some(a) = axis.try_normalize() else { return LinearKind::Member };
        if a.z.abs() >= 1f64.to_radians().cos() {
            LinearKind::Column
        } else if a.z.abs() <= 1f64.to_radians().sin() {
            LinearKind::Beam
        } else {
            LinearKind::Member
        }
    }

    /// The kind of a run of a building service; none for a member, whose kind follows its axis.
    pub fn of_service(role: LinearRole) -> Option<LinearKind> {
        match role {
            LinearRole::Member => None,
            LinearRole::Duct => Some(LinearKind::Duct),
            LinearRole::Pipe => Some(LinearKind::Pipe),
            LinearRole::CableTray => Some(LinearKind::CableTray),
        }
    }

    /// Its IFC class (IFC4.3), the output vocabulary of the kind.
    pub fn ifc_class(self) -> &'static str {
        match self {
            LinearKind::Beam => "IfcBeam",
            LinearKind::Column => "IfcColumn",
            LinearKind::Member => "IfcMember",
            LinearKind::Duct => "IfcDuctSegment",
            LinearKind::Pipe => "IfcPipeSegment",
            LinearKind::CableTray => "IfcCableCarrierSegment",
            LinearKind::Pile => "IfcPile",
            LinearKind::ReinforcingBar => "IfcReinforcingBar",
            LinearKind::Skirting => "IfcCovering",
        }
    }

    /// The role it is stored with: a run of a service its own, every other kind a member.
    pub fn service_role(self) -> LinearRole {
        match self {
            LinearKind::Duct => LinearRole::Duct,
            LinearKind::Pipe => LinearRole::Pipe,
            LinearKind::CableTray => LinearRole::CableTray,
            _ => LinearRole::Member,
        }
    }

    /// What two linear elements become where they meet, `self` being the one whose end it is and
    /// `other` the one it meets: the one rule table of connections, whatever the kinds. Two of
    /// one service kind get fittings; every other pair is joined as members are.
    pub fn join_rules(self, other: LinearKind) -> JoinRules {
        if self.is_service() && self == other {
            JoinRules { end_to_end: Make::Bend, end_to_side: Make::Tee, in_line: Some(Make::Transition) }
        } else {
            JoinRules { end_to_end: Make::MitreOrButt, end_to_side: Make::Butt, in_line: None }
        }
    }

    /// Whether elements of this kind and of `other` that touch are parts of one connected run: a
    /// frame of beams, columns and members is one, a run of ducts another, and a duct and a pipe
    /// never are.
    pub fn runs_with(self, other: LinearKind) -> bool {
        self == other || (self.is_member() && other.is_member())
    }

    /// Whether it is a run of a building service (it has a service, fittings and a fall).
    pub fn is_service(self) -> bool {
        matches!(self, LinearKind::Duct | LinearKind::Pipe | LinearKind::CableTray)
    }

    /// Whether a run of it that starts above or below the end of another of its kind gets a
    /// riser of its own profile between them, and a run over a connector one to it: a duct, a
    /// pipe or a cable tray does; a beam at another height does not (a column is placed).
    pub fn has_risers(self) -> bool {
        self.is_service()
    }

    /// Whether it is a structural member: a beam, a column or another member.
    pub fn is_member(self) -> bool {
        matches!(self, LinearKind::Beam | LinearKind::Column | LinearKind::Member)
    }

    /// Whether its section is round: a pipe's always, a duct's and that of what carries cables
    /// when the round section is chosen (`chosen`), no other kind's.
    pub fn is_round(self, chosen: bool) -> bool {
        self == LinearKind::Pipe || (matches!(self, LinearKind::Duct | LinearKind::CableTray) && chosen)
    }

    /// Whether the section, round or rectangular, is a choice of the kind: a duct's.
    pub fn has_section_choice(self) -> bool {
        self == LinearKind::Duct
    }

    /// Whether it can have insulation round it: what carries air or water.
    pub fn takes_insulation(self) -> bool {
        matches!(self, LinearKind::Duct | LinearKind::Pipe)
    }

    /// Whether it may have a lining inside it: a duct.
    pub fn takes_lining(self) -> bool {
        self == LinearKind::Duct
    }

    /// Whether the type it is of alone says whether its section is round: what carries cables is
    /// a tray or a ladder, or a conduit.
    pub fn has_section_of_type(self) -> bool {
        self == LinearKind::CableTray
    }

    /// Whether it has a strength class (a steel grade, a concrete class, a timber class).
    pub fn takes_grade(self) -> bool {
        self.is_member() || self == LinearKind::Pile
    }

    /// Whether it falls along its run (a pipe does, for its drainage).
    pub fn takes_fall(self) -> bool {
        self == LinearKind::Pipe
    }

    /// Whether it may carry reinforcement of its own (bars and stirrups in a concrete member).
    pub fn may_carry_reinforcement(self) -> bool {
        self.takes_grade()
    }

    /// Whether it may be registered as a pile: only a column stands upright on the ground as a
    /// pile does.
    pub fn may_register_as_pile(self) -> bool {
        self == LinearKind::Column
    }

    /// Whether it may be made a reinforcing bar by hand: a member of the structure, not a run of
    /// a service and not what already is a pile or a bar.
    pub fn may_become_reinforcing_bar(self) -> bool {
        self.is_member()
    }

    /// Whether the edit mode gives it grips on its ends and sides. A reinforcing bar has its own
    /// way of being changed (its reinforcement).
    pub fn has_grips(self) -> bool {
        self != LinearKind::ReinforcingBar
    }

    /// Whether it can be a row of the pile schedule when it ends on the ground: a pile always, a
    /// column that ends there.
    pub fn is_pile_candidate(self) -> bool {
        matches!(self, LinearKind::Pile | LinearKind::Column)
    }

    /// The carriers of the service types a run of this kind takes, the usual one first; none for
    /// a member.
    pub fn carriers(self) -> impl Iterator<Item = bim_library::service::Carrier> {
        let role = self.library_role().filter(|_| self.is_service());
        bim_library::service::Carrier::ALL.into_iter().filter(move |c| Some(c.role()) == role)
    }

    /// The library's role of the type this kind takes; none for a reinforcing bar, which has no
    /// type of the library.
    pub fn library_role(self) -> Option<bim_library::LinearRole> {
        use bim_library::LinearRole as R;
        Some(match self {
            LinearKind::Beam => R::Beam,
            LinearKind::Column => R::Column,
            LinearKind::Member => R::Member,
            LinearKind::Duct => R::Duct,
            LinearKind::Pipe => R::Pipe,
            LinearKind::CableTray => R::CableTray,
            LinearKind::Pile => R::Pile,
            LinearKind::Skirting => R::Skirting,
            LinearKind::ReinforcingBar => return None,
        })
    }
}

/// The kind a type of the library makes. The library's mullion is a member of the kernel: it has
/// no kind of its own (yet).
impl From<bim_library::LinearRole> for LinearKind {
    fn from(role: bim_library::LinearRole) -> LinearKind {
        use bim_library::LinearRole as R;
        match role {
            R::Beam => LinearKind::Beam,
            R::Column => LinearKind::Column,
            R::Member | R::Mullion => LinearKind::Member,
            R::Skirting => LinearKind::Skirting,
            R::Duct => LinearKind::Duct,
            R::Pipe => LinearKind::Pipe,
            R::CableTray => LinearKind::CableTray,
            R::Pile => LinearKind::Pile,
        }
    }
}

impl LinearRole {
    /// The library's role of a run of a service; none for a member, which has no fittings.
    pub fn library_role(self) -> Option<bim_library::LinearRole> {
        LinearKind::of_service(self).and_then(LinearKind::library_role)
    }

    /// The role a run is stored with that a library role names: a service its own, any other
    /// role a member.
    pub fn of_library(role: bim_library::LinearRole) -> LinearRole {
        LinearKind::from(role).service_role()
    }
}

/// The service an element of a building's installations belongs to: what flows through a run, a
/// fitting, a terminal or an appliance. Elements joined to each other in one service are one
/// system (IfcDistributionSystem); two runs of different services are never joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    SupplyAir,
    ReturnAir,
    ExhaustAir,
    HeatingSupply,
    HeatingReturn,
    ColdWater,
    HotWater,
    Waste,
    RainWater,
    Gas,
    /// The water of a sprinkler installation or a fire hose.
    FireWater,
    Power,
    Data,
}

impl Service {
    pub const ALL: [Service; 13] = [
        Service::SupplyAir,
        Service::ReturnAir,
        Service::ExhaustAir,
        Service::HeatingSupply,
        Service::HeatingReturn,
        Service::ColdWater,
        Service::HotWater,
        Service::Waste,
        Service::RainWater,
        Service::Gas,
        Service::FireWater,
        Service::Power,
        Service::Data,
    ];

    /// Its key: what a file and a type of the library hold it by.
    pub fn key(self) -> &'static str {
        match self {
            Service::SupplyAir => "supply_air",
            Service::ReturnAir => "return_air",
            Service::ExhaustAir => "exhaust_air",
            Service::HeatingSupply => "heating_supply",
            Service::HeatingReturn => "heating_return",
            Service::ColdWater => "cold_water",
            Service::HotWater => "hot_water",
            Service::Waste => "waste",
            Service::RainWater => "rain_water",
            Service::Gas => "gas",
            Service::FireWater => "fire_water",
            Service::Power => "power",
            Service::Data => "data",
        }
    }

    pub fn of_key(key: &str) -> Option<Service> {
        Service::ALL.into_iter().find(|s| s.key() == key)
    }

    /// The role of the runs that carry it.
    pub fn role(self) -> LinearRole {
        match self {
            Service::SupplyAir | Service::ReturnAir | Service::ExhaustAir => LinearRole::Duct,
            Service::Power | Service::Data => LinearRole::CableTray,
            _ => LinearRole::Pipe,
        }
    }

    /// Its name (English).
    pub fn name(self) -> &'static str {
        match self {
            Service::SupplyAir => "Supply air",
            Service::ReturnAir => "Return air",
            Service::ExhaustAir => "Exhaust air",
            Service::HeatingSupply => "Heating supply",
            Service::HeatingReturn => "Heating return",
            Service::ColdWater => "Cold water",
            Service::HotWater => "Hot water",
            Service::Waste => "Waste water",
            Service::RainWater => "Rain water",
            Service::Gas => "Gas",
            Service::FireWater => "Fire water",
            Service::Power => "Power",
            Service::Data => "Data",
        }
    }

    /// The predefined type of its IfcDistributionSystem (IFC4).
    pub fn ifc_system(self) -> &'static str {
        match self {
            Service::SupplyAir | Service::ReturnAir => "VENTILATION",
            Service::ExhaustAir => "EXHAUST",
            Service::HeatingSupply | Service::HeatingReturn => "HEATING",
            Service::ColdWater => "DOMESTICCOLDWATER",
            Service::HotWater => "DOMESTICHOTWATER",
            Service::Waste => "WASTEWATER",
            Service::RainWater => "RAINWATER",
            Service::Gas => "GAS",
            Service::FireWater => "FIREPROTECTION",
            Service::Power => "ELECTRICAL",
            Service::Data => "DATA",
        }
    }
}

/// A rectangular opening in a wall: `along` the axis from its start to the opening's near side,
/// `sill` above the wall's base, `width` × `height`. An opening with no sill (a door) cuts the
/// wall's bottom edge; any other keeps wall below, above and on both sides.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub along: f64,
    pub sill: f64,
    pub width: f64,
    pub height: f64,
    /// In a framed system: how this opening is framed where it is not as its system's type frames
    /// openings. A wall's opening has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framing: Option<OpeningFraming>,
}

/// The framing of one opening where it departs from its system's type: a header of its own
/// height, and more king studs or trimmers either side than one. What it leaves out is the type's.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct OpeningFraming {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kings: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trimmers: Option<u8>,
    /// In a lying system (a floor): the opening is round, drilled, its `width` the diameter.
    #[serde(default, skip_serializing_if = "is_false")]
    pub round: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Opening {
    /// How many king studs and how many trimmers stand either side of it in a frame: one of each,
    /// unless its own framing says two.
    pub fn studs_beside(&self) -> (u8, u8) {
        let own = self.framing.unwrap_or_default();
        (own.kings.unwrap_or(1).clamp(1, 2), own.trimmers.unwrap_or(1).clamp(1, 2))
    }
}

/// The form of a planar element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanarForm {
    /// A wall standing on its axis from `start` to `end` at height `base`, `height` high, centred
    /// on the axis.
    Wall { start: DVec2, end: DVec2, base: f64, height: f64 },
    /// A slab under `top`, of `outline` with `holes`.
    Slab {
        outline: Vec<DVec2>,
        #[serde(default)]
        holes: Vec<Vec<DVec2>>,
        top: f64,
        /// How far each edge of the outline bows: entry `i` is the bulge of the edge from corner
        /// `i` to the next (the tangent of a quarter of the arc's angle, above zero where the
        /// edge bows to the right of its way). Empty, or 0 for an edge: straight.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bulges: Vec<f64>,
        /// What the slab is: a floor, a roof or a ceiling. A floor is not written.
        #[serde(default, skip_serializing_if = "SlabRole::is_floor")]
        role: SlabRole,
        /// How it rises from one of its edges (a roof's plane). None: it lies level.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slope: Option<Slope>,
    },
    /// A stair from `base` up `height` in `risers` equal steps: a tread on every step but the
    /// last, which is the floor it reaches. The element's thickness is how thick it is under its
    /// treads. See [`StairShape`] for where its treads lie.
    Stair {
        base: f64,
        height: f64,
        risers: usize,
        shape: StairShape,
        /// A railing on both sides of its flights: a baluster on every tread and a handrail over
        /// them (a stair along a line; one in an outline has none).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        railing: bool,
    },
}

fn none(count: &usize) -> bool {
    *count == 0
}

/// What a slab is in the building: it is made the same, and classed and listed by this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlabRole {
    #[default]
    Floor,
    Roof,
    Ceiling,
    /// A slab one walks or drives up: it rises from its lower end to its upper one.
    Ramp,
}

impl SlabRole {
    pub fn is_floor(&self) -> bool {
        *self == SlabRole::Floor
    }
}

/// A bulge this small is a straight edge.
const STRAIGHT: f64 = 1e-9;
/// An arc is made of chords that each turn at most this far (radians).
const CHORD_TURN: f64 = std::f64::consts::PI / 16.0;

/// The middle and the radius of the arc from `a` to `b` with `bulge`, the angle it starts at and
/// the angle it turns through (above zero: counter-clockwise). `None` where it is straight.
pub fn arc_of(a: DVec2, b: DVec2, bulge: f64) -> Option<(DVec2, f64, f64, f64)> {
    let chord = b - a;
    let length = chord.length();
    if bulge.abs() < STRAIGHT || !positive(length) {
        return None;
    }
    let left = DVec2::new(-chord.y, chord.x) / length;
    let centre = (a + b) / 2.0 + left * (length / 2.0 * (1.0 - bulge * bulge) / (2.0 * bulge));
    let from = a - centre;
    Some((centre, from.length(), from.y.atan2(from.x), 4.0 * bulge.atan()))
}

/// The points of the edge from `a` to `b` with `bulge`, `a` first and without `b`: `a` alone where
/// it is straight, else the arc in chords.
pub fn arc_points(a: DVec2, b: DVec2, bulge: f64) -> Vec<DVec2> {
    arc_chords(a, b, bulge, CHORD_TURN)
}

/// [`arc_points`] in chords that each turn at most `most` radians.
fn arc_chords(a: DVec2, b: DVec2, bulge: f64, most: f64) -> Vec<DVec2> {
    let Some((centre, radius, start, turn)) = arc_of(a, b, bulge) else { return vec![a] };
    let n = ((turn.abs() / most).ceil() as usize).max(2);
    std::iter::once(a).chain((1..n).map(|k| centre + radius * DVec2::from_angle(start + turn * k as f64 / n as f64))).collect()
}

/// The bulge of the arc from `a` to `b` through `p`; 0 where the three lie on one line.
pub fn bulge_through(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    let side = (b - a).perp_dot(p - a);
    if side.abs() < 1e-9 * a.distance_squared(b).max(1e-12) {
        return 0.0;
    }
    // the angle the chord is seen under from `p` gives how far the arc turns
    let seen = (a - p).angle_to(b - p).abs();
    ((std::f64::consts::PI - seen) / 2.0).tan() * -side.signum()
}

/// The point halfway the arc from `a` to `b` with `bulge` (the middle of the edge when straight).
pub fn arc_middle(a: DVec2, b: DVec2, bulge: f64) -> DVec2 {
    let Some((centre, radius, start, turn)) = arc_of(a, b, bulge) else { return (a + b) / 2.0 };
    centre + radius * DVec2::from_angle(start + turn / 2.0)
}

/// A corner of a wall's elevation, in fractions of its length and height, and the point the edge
/// that leaves it passes through when that edge is an arc.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallCorner {
    pub at: DVec2,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<DVec2>,
}

impl WallCorner {
    /// The corners (fractions) of a ring drawn at its size; `fraction` makes a drawn point one.
    pub fn ring(corners: &[DVec2], bulges: &[f64], fraction: impl Fn(DVec2) -> DVec2) -> Vec<WallCorner> {
        let n = corners.len();
        (0..n)
            .map(|i| {
                let bulge = bulges.get(i).copied().unwrap_or(0.0);
                let through = (bulge.abs() >= STRAIGHT).then(|| fraction(arc_middle(corners[i], corners[(i + 1) % n], bulge)));
                WallCorner { at: fraction(corners[i]), through }
            })
            .collect()
    }

    /// The corners and the bulges of `ring` at a wall of `size`.
    pub fn drawn(ring: &[WallCorner], size: DVec2) -> (Vec<DVec2>, Vec<f64>) {
        let n = ring.len();
        let bulges = (0..n).map(|i| ring[i].through.map_or(0.0, |p| bulge_through(ring[i].at * size, ring[(i + 1) % n].at * size, p * size))).collect();
        (ring.iter().map(|c| c.at * size).collect(), bulges)
    }
}

/// A wall's arcs are made of chords that each turn at most this far (radians): it is seen from
/// the side, where a chord shows.
const WALL_CHORD_TURN: f64 = std::f64::consts::PI / 48.0;

impl Element {
    /// The rings of a wall's elevation, in fractions of its size: as they are kept, or with their
    /// arcs made anew at the size the wall has now.
    pub fn wall_rings(&self) -> std::borrow::Cow<'_, [Vec<DVec2>]> {
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, height, .. }, .. }) = &self.shape else { return (&self.wall_profile[..]).into() };
        let size = DVec2::new(start.distance(*end), *height);
        if self.wall_curves.is_empty() || !positive(size.min_element()) {
            return (&self.wall_profile[..]).into();
        }
        let rings: Vec<Vec<DVec2>> = self
            .wall_curves
            .iter()
            .map(|ring| {
                let (corners, bulges) = WallCorner::drawn(ring, size);
                let n = corners.len();
                // (what an arc reaches past the wall's own size is let go)
                (0..n)
                    .flat_map(|i| arc_chords(corners[i], corners[(i + 1) % n], bulges[i], WALL_CHORD_TURN))
                    .map(|p| (p / size).clamp(DVec2::ZERO, DVec2::ONE))
                    .collect()
            })
            .collect();
        rings.into()
    }
}

/// `outline` with its bowed edges in chords: the ring a solid is made of.
pub fn bowed(outline: &[DVec2], bulges: &[f64]) -> Vec<DVec2> {
    let n = outline.len();
    (0..n).flat_map(|i| arc_points(outline[i], outline[(i + 1) % n], bulges.get(i).copied().unwrap_or(0.0))).collect()
}

/// A planar element: a wall or a slab, `thickness` thick, with openings (walls only). With a
/// build-up, it is made of the build-up's layers and is as thick as they are together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanarDef {
    pub form: PlanarForm,
    pub thickness: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Opening>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_up: Option<BuildUpDef>,
}

/// A layer of a planar element: a material (a key of the project's library) and a thickness. A
/// cavity (an air layer) takes up its room but has no solid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerDef {
    pub material: String,
    pub thickness: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cavity: bool,
}

/// A planar element's build-up: its type (the id of a build-up in the project's library) and the
/// type's layers, copied, so the element is whole without the library. A wall's layers run from
/// its exterior face in, its exterior on the right walking from start to end (as in Open BIM
/// Studio); a slab's from its top down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildUpDef {
    pub id: String,
    pub layers: Vec<LayerDef>,
}

impl BuildUpDef {
    /// The build-up of the library's build-up `id`; a layer of a material hatched as air is a
    /// cavity. `None` when the library has no such build-up.
    pub fn from_library(library: &bim_library::Library, id: &str) -> Option<Self> {
        let b = library.buildup(id)?;
        let layers = b
            .layers
            .iter()
            .map(|l| LayerDef {
                material: l.material.clone(),
                thickness: l.thickness,
                cavity: library.material(&l.material).is_some_and(|m| m.hatch == bim_library::HatchKind::Air),
            })
            .collect();
        Some(Self { id: b.id.clone(), layers })
    }

    /// The layers together.
    pub fn thickness(&self) -> f64 {
        self.layers.iter().map(|l| l.thickness).sum()
    }

    /// Checks the layers: each thicker than the linear tolerance, and at least one not a cavity.
    pub fn check(&self) -> Result<(), Refusal> {
        if self.layers.iter().any(|l| !positive(l.thickness)) {
            return Err(Refusal::NotPositive);
        }
        if self.layers.iter().all(|l| l.cavity) {
            return Err(Refusal::NoLayers);
        }
        Ok(())
    }
}

impl PlanarDef {
    /// How thick it is: its build-up's layers together, else its own thickness.
    pub fn total_thickness(&self) -> f64 {
        self.build_up.as_ref().map_or(self.thickness, BuildUpDef::thickness)
    }

    /// It with build-up `build_up` (or none): its thickness becomes the build-up's.
    pub fn with_build_up(mut self, build_up: Option<BuildUpDef>) -> Self {
        if let Some(b) = &build_up {
            self.thickness = b.thickness();
        }
        self.build_up = build_up;
        self
    }
}

/// A system: a vertical domain on its line from `start` to `end`, from `base` up `height`,
/// divided into equal bays about `spacing` (along, up) apart. Members of `member` (width in the
/// face, depth across it) run on the division lines; panels `panel` thick fill the bays. A type
/// (`system_type`, copied from a library) adds a running bond, the materials and layers across the
/// face ([`crate::system`]). A framed type (a timber frame) frames `openings` in the face, measured
/// as a wall's from the system's start and base; a system on a grid (brickwork, a curtain wall) is
/// cut where they lie, its panels and its members ending at them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemDef {
    pub start: DVec2,
    pub end: DVec2,
    pub base: f64,
    pub height: f64,
    pub spacing: DVec2,
    pub member: DVec2,
    pub panel: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_type: Option<crate::system::SystemTypeDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Opening>,
    /// A framed system made in prefab units: where the user wants a joint between two units,
    /// along its line from its start. These come first; its type splits what lies between them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<f64>,
    /// A lying system (a floor, a ceiling) laid in an outline: the outline in plan. It is laid
    /// along its line over the rectangle that holds the outline and cut to it; its openings are
    /// measured from its line's start. A standing system that is not a rectangle (a corner off,
    /// a gable): the outline in its own face, each point along its line from its start and up
    /// from its base; it is made as the rectangle and cut to it. Empty: the rectangle its line
    /// and its `height` make.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<DVec2>,
    /// How its bays are divided along its line, where this system does not follow its type:
    /// equal ones, or whole ones with what is left at the end, at the start or at both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub division: Option<Division>,
    /// A curtain wall's own grid, once its lines were moved, added or taken away, or a bay got a
    /// panel of its own (see [`OwnGrid`]); none: equal bays about `spacing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<OwnGrid>,
    /// A lying system that slopes (a roof's plane): how steeply it rises from its line, the
    /// eave, to its left (radians). Its top is at its `base` there; its width, its outline and
    /// its openings are measured in plan.
    #[serde(default, skip_serializing_if = "is_level")]
    pub pitch: f64,
}

fn is_level(pitch: &f64) -> bool {
    *pitch == 0.0
}

/// The grid of a curtain wall that is its own, in place of equal bays: where its lines stand
/// between its edges, and the bays whose panel is not the glass of the rest. It counts for a
/// system with members on a stacked grid (a curtain wall); a framed or a bonded system keeps the
/// grid of its type.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OwnGrid {
    /// Omit the lower horizontal rail of a frame that opens down to the floor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open_base: bool,
    /// The vertical lines between its ends: how far along from its start, ascending.
    #[serde(default)]
    pub along: Vec<f64>,
    /// The horizontal lines between its foot and its head: how far up from its base, ascending.
    #[serde(default)]
    pub up: Vec<f64>,
    /// The bays with a panel of their own: the column (from its start) and the row (from its
    /// foot), and what fills it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<(usize, usize, BayPanel)>,
    /// Slots occupied by independent linear elements. A column with no
    /// row is a full upright. A row is the rail in that bay.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub released: Vec<(usize, Option<usize>)>,
}

/// What fills a bay of a curtain wall in place of its glass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BayPanel {
    /// Nothing: the bay is open.
    Open,
    /// A closed panel, of what the members are made of.
    Solid,
    /// A door leaf in the bay.
    Door,
}

impl OwnGrid {
    /// Keep a released slot on its line when a grid stop is inserted or
    /// removed. A split rail stays with the first bay, like its panel.
    pub fn shift_slots(&mut self, upright: bool, index: usize, inserting: bool) {
        let stop = index + 1;
        self.released.retain_mut(|(column, row)| {
            let at = if upright { column } else if let Some(r) = row { r } else { return true };
            if inserting {
                if *at >= stop { *at += 1; }
            } else if *at == stop {
                return false;
            } else if *at > stop {
                *at -= 1;
            }
            true
        });
    }

    /// The equal grid of a face `length` by `height` in bays about `spacing`, as lines of its own.
    pub fn equal(length: f64, height: f64, spacing: DVec2) -> Self {
        let lines = |extent: f64, pitch: f64| {
            let n = ((extent / pitch).round().clamp(1.0, 1e6)) as usize;
            (1..n).map(|k| extent * k as f64 / n as f64).collect::<Vec<_>>()
        };
        Self { along: lines(length, spacing.x), up: lines(height, spacing.y), ..Self::default() }
    }

    /// This grid on a face that begins at `from` of the one it was made for (along its line, and
    /// up) and is `size` large: its lines stay where they stand. A line nearer than `least` to
    /// an edge of the new face, or outside it, goes, with the bays past it.
    pub fn on_face(&self, from: DVec2, size: DVec2, least: f64) -> Self {
        // the lines kept, and how many went before and after them
        let cut = |lines: &[f64], from: f64, size: f64| {
            let moved: Vec<f64> = lines.iter().map(|q| q - from).collect();
            let before = moved.iter().filter(|q| **q < least).count();
            let kept: Vec<f64> = moved[before..].iter().copied().filter(|q| *q <= size - least).collect();
            let after = lines.len() - before - kept.len();
            (kept, before, after)
        };
        let (along, left, right) = cut(&self.along, from.x, size.x);
        let (up, below, above) = cut(&self.up, from.y, size.y);
        // bay `k` of `lines` lines, and line `k` counted with the edges, on the new face: an edge
        // of the old face is one of the new only where no line went on that side
        let bay = |k: usize, lines: usize, before: usize, after: usize| (k >= before && k + after <= lines).then(|| k - before);
        let line = |k: usize, lines: usize, before: usize, after: usize| {
            ((before == 0 || k > before) && (after == 0 || k + after < lines + 1)).then(|| k - before)
        };
        let (columns, rows) = (self.along.len(), self.up.len());
        Self {
            open_base: self.open_base && below == 0,
            panels: self.panels.iter().filter_map(|&(c, r, p)| Some((bay(c, columns, left, right)?, bay(r, rows, below, above)?, p))).collect(),
            released: self.released.iter().filter_map(|&(c, r)| match r {
                None => Some((line(c, columns, left, right)?, None)),
                Some(r) => Some((bay(c, columns, left, right)?, Some(line(r, rows, below, above)?))),
            }).collect(),
            along,
            up,
        }
    }

    /// What fills bay (`column`, `row`), when it is not glass.
    pub fn panel(&self, column: usize, row: usize) -> Option<BayPanel> {
        self.panels.iter().find(|(c, r, _)| (*c, *r) == (column, row)).map(|(_, _, p)| *p)
    }

    /// Its lines with the edges, along and up: from 0 to `length` and to `height`.
    pub fn stops(&self, length: f64, height: f64) -> (Vec<f64>, Vec<f64>) {
        let with = |lines: &[f64], extent: f64| std::iter::once(0.0).chain(lines.iter().copied()).chain(std::iter::once(extent)).collect::<Vec<_>>();
        (with(&self.along, length), with(&self.up, height))
    }
}

pub use bim_library::system::Division;

/// An element's definition, by base element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Point(PointDef),
    Linear(LinearDef),
    Planar(PlanarDef),
    System(SystemDef),
    Connection(ConnectionDef),
}

/// Where the top of an element reaches: a level (its IfcX path) and how far above it (metres;
/// below it when negative). A wall's or a standing system's height, or a column's top end, is
/// worked out from it whenever the level moves; with none the element keeps its own height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Top {
    pub level: String,
    #[serde(default)]
    pub offset: f64,
}

/// An element: its id, name, tile, level and definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub id: ElementId,
    pub name: String,
    /// The tile whose frame its coordinates are in: the one holding its placement origin.
    pub tile: TileKey,
    /// The level it is placed on (the level's IfcX path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    /// The level its top reaches, if it reaches one (see [`Top`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<Top>,
    /// The strength class of what it is made of, when it is given: a steel grade (S235), a
    /// concrete class (C30/37), a timber class (C24).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<String>,
    /// What a linear element has of its kind: a pile's number, mark, type and zone, a reinforcing
    /// bar's leg (see [`LinearData`]). A file holds them as loose fields of the element.
    #[serde(flatten)]
    pub kind_data: crate::kind_data::LinearData,
    /// Set on a slab that is a driving zone: what it gives the piles locked to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<crate::pile::DrivingZone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reinforcement_areas: Vec<crate::reinforcement::Area>,
    /// The reinforcement of a concrete member with a rectangular section, when it is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinforcement: Option<crate::reinforcement::Reinforcement>,
    /// The nets in a slab or a wall, when they are given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nets: Option<crate::reinforcement::Nets>,
    /// Nets over a part of a slab or a wall, besides those all over it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bar_areas: Vec<crate::reinforcement::BarArea>,
    /// The concrete cover of a slab or a wall, when it was given one; else the usual one (see
    /// [`Element::covers`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<crate::reinforcement::Cover>,
    /// Reinforcement drawn besides the usual one: stirrups or bars over a stretch of a
    /// reinforced member, bars along a line in a slab with nets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<crate::reinforcement::Extra>,
    /// The service it belongs to, when it is part of an installation (see [`Service`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<Service>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_type: Option<String>,
    /// The insulation round it, on a duct or a pipe that has any (see [`Element::insulated`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insulation: Option<Box<crate::Insulation>>,
    /// The lining inside it, on a duct that has any (see [`Element::lined`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lining: Option<Box<crate::Insulation>>,
    /// How a run of a building service is laid: rigid, flexible, or not worked out yet (see
    /// [`Element::laid_as`]).
    #[serde(default, skip_serializing_if = "crate::Laid::is_rigid")]
    pub laid: crate::Laid,
    /// What closes it round the runs that go through it, on a sleeve or an opening that is fire
    /// stopped (see [`crate::fire_stop`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire_stop: Option<Box<crate::fire_stop::FireStop>>,
    /// How much a terminal of an installation takes or gives (cubic metres an hour), when it is
    /// said: what the runs to it carry follows (see [`crate::Model::flows`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<f64>,
    /// What is said of a fitting or an appliance of an installation: what it loses of the
    /// pressure, and the number it is ordered by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fitting: Option<Box<crate::flow::loss::FittingData>>,
    /// The object type of the library (by its id) a door, a window, an object or a stair is of,
    /// when it is of one: its size is then the type's. An earlier file has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_type: Option<String>,
    /// The connectors of its object type, where that has its own (see [`Element::connectors`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub type_connectors: Vec<TypeConnector>,
    /// The roof or floor whose underside a wall reaches up to: what of the wall lies above it,
    /// within its outline, is cut away (see `Model::body`). None: the wall is as high as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under: Option<ElementId>,
    /// The floor or roof a wall stands on: what of the wall lies below its top face, within its
    /// outline, is cut away. None: the wall goes down to its own base.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<ElementId>,
    /// Immutable component identity in the source document, independent of the current profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Box<std::collections::BTreeMap<String, String>>>,
    /// Planar regions of a shaped slab, relative to its first outline point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<Box<crate::surface::Surface>>,
    /// Source design plus the elevation members required to regenerate its body offline.
    #[serde(default, skip_serializing_if="Option::is_none")]
    pub studio: Option<Box<crate::studio::StudioDesign>>,
    /// End cuts and recesses in host coordinates, retained when the axis or size changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fitted: Option<crate::fitted::FittedForm>,
    /// Elevation rings in fractions of wall length and height. Empty means rectangular.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wall_profile: Vec<Vec<DVec2>>,
    /// The same rings by their corners, where an edge of one is an arc: the profile's own chords
    /// are then made anew from these at the wall's size, so an arc stays one. Empty: no arcs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wall_curves: Vec<Vec<WallCorner>>,
    /// What it is when it is cast into another element (an anchor, a sleeve, a plate), and which
    /// element holds it (see [`crate::cast_in`]). Its shape is a point element then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast_in: Option<crate::cast_in::CastIn>,
    /// The draft of an opening element, and the door or window it is made for (see
    /// [`crate::void`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub void: Option<crate::void::VoidForm>,
    /// Its mark: what a drawing, a schedule and the workshop call it by (see
    /// [`crate::numbering`]). A pile and an assembly have marks of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    /// Properties the user gave it, each a name with what it says, in their order: among them when
    /// it is built and what it costs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<(String, String)>,
    /// The phases of the project it is made in and demolished in, when it says so.
    #[serde(default, skip_serializing_if = "Phased::is_unsaid")]
    pub phase: Phased,
    /// What it takes of the electric installation, or what it feeds (see [`crate::electric`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub electric: Option<Box<crate::electric::Electric>>,
    /// What its faces are kept flush with (see [`crate::ties`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ties: Vec<crate::ties::Tie>,
    /// The sides finished in a material of their own (see [`crate::paint`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paint: Vec<crate::paint::Paint>,
    /// How far the axis of a wall bows between its ends, as the bulge of an edge of a slab (see
    /// [`crate::bowed`]); none for a straight one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bow: Option<f64>,
    /// What it is turned by out of its upright place, when it is (see [`crate::tilt`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt: Option<crate::tilt::Tilt>,
    /// The loads a floor is laid out for, when they are given: what its structural plan says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loads: Option<FloorLoads>,
    pub shape: Shape,
}

/// In which phase of the project an element is made and in which it is demolished, by the names
/// the project has for them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phased {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<String>,
}

impl Phased {
    fn is_unsaid(&self) -> bool {
        *self == Self::default()
    }
}

/// A load on a floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FloorLoad {
    /// What its use puts on it.
    Imposed,
    /// Light partitions, spread over it.
    Partitions,
    /// Its finish: a screed, tiles, a ceiling under it.
    Finish,
}

/// The loads on a floor besides its own weight (kN/m²), 0 where there is none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FloorLoads {
    pub imposed: f64,
    pub partitions: f64,
    pub finish: f64,
}

impl FloorLoads {
    pub fn of(&self, load: FloorLoad) -> f64 {
        match load {
            FloorLoad::Imposed => self.imposed,
            FloorLoad::Partitions => self.partitions,
            FloorLoad::Finish => self.finish,
        }
    }

    pub fn with(mut self, load: FloorLoad, value: f64) -> Self {
        match load {
            FloorLoad::Imposed => self.imposed = value,
            FloorLoad::Partitions => self.partitions = value,
            FloorLoad::Finish => self.finish = value,
        }
        self
    }

    /// Whether there is no load at all.
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

impl Element {
    /// An element whose `shape` is given in project coordinates: it is placed in the tile that
    /// holds its placement origin, its coordinates turned into that tile's frame. Its id is set
    /// when it is added to a model.
    pub fn in_project(grid: &TileGrid, name: impl Into<String>, level: Option<String>, mut shape: Shape) -> Self {
        let tile = shape.placement().map_or(TileKey::default(), |p| grid.tile_of(p));
        shape.translate(-grid.origin(tile));
        Self { id: ElementId(0), name: name.into(), tile, level, top: None, grade: None, service: None, service_type: None, insulation: None, lining: None, laid: Default::default(), fire_stop: None, flow: None, fitting: None, object_type: None, type_connectors: Vec::new(), under: None, on: None, reinforcement: None, nets: None, bar_areas: Vec::new(), cover: None, extras: Vec::new(), kind_data: Default::default(), zone: None, source: None, studio: None, surface: None, fitted: None, wall_profile: Vec::new(), wall_curves: Vec::new(), reinforcement_areas: Vec::new(), cast_in: None, void: None, mark: None, facts: Vec::new(), phase: Phased::default(), electric: None, ties: Vec::new(), paint: Vec::new(), bow: None, tilt: None, loads: None, shape }
    }

    /// Where the runs of the building services connect to it, in the frame of its tile: the
    /// connectors of its object type, else those of its role. None on what is no point element.
    pub fn connectors(&self) -> Vec<Connector> {
        match &self.shape {
            Shape::Point(p) => p.connectors_as(&self.type_connectors),
            _ => Vec::new(),
        }
    }

    /// The same element, with all that is said of it, with `shape`, given in project coordinates.
    pub fn reshaped(&self, grid: &TileGrid, shape: Shape) -> Self {
        // a side with a cover of its own keeps it when its outline gets or loses a corner
        let outline = |shape: &Shape| match shape {
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) => outline.clone(),
            _ => Vec::new(),
        };
        let cover = self.cover.clone().map(|c| if c.sides.is_empty() && c.classes.is_empty() { c } else { c.follow(&outline(&self.shape_in_project(grid)), &outline(&shape)) });
        // what is drawn in a slab stays where it is when the outline itself changes; a slab that
        // is moved or turned takes it along
        let (mut bar_areas, mut extras) = (self.bar_areas.clone(), self.extras.clone());
        if !bar_areas.is_empty() || !extras.is_empty() {
            if let (Shape::Planar(was), Shape::Planar(now)) = (self.shape_in_project(grid), &shape) {
                if !crate::reinforcement::same_outline(&was.form, &now.form) {
                    crate::reinforcement::carried(&mut bar_areas, &mut extras, &was.form, &now.form, |p| p);
                }
            }
        }
        // the drains of a slab stay where they are too: they are told from its first point
        let mut surface = self.surface.clone();
        if let Some(falls) = surface.as_mut().and_then(|s| s.falls.as_mut()) {
            if let (Shape::Planar(was), Shape::Planar(now)) = (self.shape_in_project(grid), &shape) {
                if let (PlanarForm::Slab { outline: a, .. }, PlanarForm::Slab { outline: b, .. }) = (&was.form, &now.form) {
                    if let (Some(a), Some(b), false) = (a.first(), b.first(), crate::reinforcement::same_outline(&was.form, &now.form)) {
                        falls.drains.iter_mut().for_each(|d| *d += *a - *b);
                    }
                }
            }
        }
        let Self { tile, shape, .. } = Self::in_project(grid, "", None, shape);
        Self { tile, shape, surface, bar_areas, cover, extras, ..self.clone() }
    }

    /// The reinforcement of a slab or a wall: its nets, its areas and what is drawn besides.
    /// `None` when it has none.
    pub fn plate_bars(&self) -> Option<crate::reinforcement::PlateBars<'_>> {
        (self.nets.is_some() || !self.bar_areas.is_empty()).then(|| crate::reinforcement::PlateBars { nets: self.nets, areas: &self.bar_areas, extras: &self.extras, cover: self.covers() })
    }

    /// The covers its reinforcement keeps, for a drawing to name: that of each face of a slab or a
    /// wall, or that on the stirrups of a member. Empty without reinforcement.
    pub fn bar_covers(&self) -> Vec<f64> {
        match (self.plate_bars(), &self.reinforcement) {
            (Some(bars), _) => {
                let cover = bars.nets.map_or_else(|| bars.cover.clone(), |n| n.covers(&bars.cover));
                [cover.top, cover.bottom, cover.side].into_iter().chain(cover.sides.iter().map(|s| s.1)).collect()
            }
            (None, r) => r.iter().map(|r| r.cover).collect(),
        }
    }

    /// The concrete cover of its faces: its own, else the usual one.
    pub fn covers(&self) -> crate::reinforcement::Cover {
        self.cover.clone().unwrap_or_default()
    }

    /// Its definition in project coordinates.
    pub fn shape_in_project(&self, grid: &TileGrid) -> Shape {
        let mut shape = self.shape.clone();
        shape.translate(grid.origin(self.tile));
        shape
    }

    /// Its base element.
    pub fn base(&self) -> BaseKind {
        self.shape.base()
    }

    /// What a linear element is, read from its fields in one place: a pile (a number or a type
    /// of its own), a reinforcing bar, a run of a service by its role, otherwise a column, a beam
    /// or a member by the way its axis runs. None for every other base element.
    pub fn linear_kind(&self) -> Option<LinearKind> {
        let Shape::Linear(l) = &self.shape else { return None };
        Some(self.kind_data.kind().unwrap_or_else(|| LinearKind::of_service(l.role).unwrap_or_else(|| LinearKind::of_axis(l.end - l.start))))
    }

    /// A pile's own data: its number, mark, type, cone resistance profile and zone; none for what
    /// is no pile.
    pub fn pile(&self) -> Option<&crate::kind_data::PileInfo> {
        self.kind_data.pile()
    }

    /// The issued pile number, when it has one (zero asks for the next on refresh).
    pub fn pile_number(&self) -> Option<u64> {
        self.pile()?.number
    }

    /// The pile mark, when it has one.
    pub fn pile_mark(&self) -> Option<&str> {
        self.pile()?.mark.as_deref()
    }

    /// What a pile has besides its number: its type, cone resistance profile and zone.
    pub fn pile_data(&self) -> Option<&crate::pile::PileData> {
        self.pile()?.data.as_ref()
    }

    /// A reinforcing bar's own data; none for what is no bar.
    pub fn bar(&self) -> Option<&crate::kind_data::BarInfo> {
        self.kind_data.bar()
    }

    /// The leg of a hairpin, when it is one.
    pub fn hairpin_leg(&self) -> Option<f64> {
        self.bar()?.hairpin_leg
    }

    /// Whether it only divides rooms and is not there: a wall of nothing but the material that says
    /// so. It closes a room in as a wall does, and has no joins, no openings and no quantities.
    pub fn is_boundary(&self) -> bool {
        matches!(&self.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, build_up: Some(b), .. }) if !b.layers.is_empty() && b.layers.iter().all(|l| l.material == bim_library::material::BOUNDARY))
    }

    /// Its IFC class (IFC4.3 names, ADR-0010).
    pub fn class(&self) -> &'static str {
        if let Some(cast) = &self.cast_in {
            return cast.kind.class();
        }
        match &self.shape {
            Shape::Point(PointDef { opening: Some(OpeningKind::Door), .. }) => "IfcDoor",
            Shape::Point(PointDef { opening: Some(OpeningKind::Window), .. }) => "IfcWindow",
            Shape::Point(PointDef { opening: Some(OpeningKind::Void), .. }) => "IfcOpeningElement",
            Shape::Point(p) => p.role.class(),
            Shape::Linear(_) => self.linear_kind().map_or("IfcMember", LinearKind::ifc_class),
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) if self.zone.is_some() => "IfcSpatialZone",
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) if self.is_boundary() => "IfcVirtualElement",
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) => "IfcWall",
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { role: SlabRole::Roof, .. }, .. }) => "IfcRoof",
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { role: SlabRole::Ceiling, .. }, .. }) => "IfcCovering",
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { role: SlabRole::Ramp, .. }, .. }) => "IfcRamp",
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) => "IfcSlab",
            Shape::Planar(PlanarDef { form: PlanarForm::Stair { .. }, .. }) => "IfcStair",
            Shape::System(s) => s.group().ifc_class(),
            // a join with parts of its own is an assembly of them; one without is a relation only
            Shape::Connection(ConnectionDef { kind: ConnectionKind::EndPlate(_) | ConnectionKind::FinPlate(_) | ConnectionKind::Splice(_) | ConnectionKind::BasePlate(_) | ConnectionKind::Gusset(_), .. }) => "IfcElementAssembly",
            Shape::Connection(c) if c.kind == ConnectionKind::Steps && c.steps.iter().any(bim_library::steps::Step::has_part) => "IfcElementAssembly",
            // a connector is one too, but for a joint that is only the shape of its members
            Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }) if j.form != bim_library::joint::Form::Dovetail => "IfcElementAssembly",
            // a fitting of a building service: the bend or the tee itself
            Shape::Connection(ConnectionDef { kind: ConnectionKind::Bend(b), .. }) => b.role.fitting_class(),
            Shape::Connection(ConnectionDef { kind: ConnectionKind::Tee(t), .. }) => t.role.fitting_class(),
            Shape::Connection(ConnectionDef { kind: ConnectionKind::Transition(t), .. }) => t.role.fitting_class(),
            Shape::Connection(ConnectionDef { kind: ConnectionKind::Cap(c), .. }) => c.role.fitting_class(),
            Shape::Connection(ConnectionDef { kind: ConnectionKind::Coupling(c), .. }) => c.role.fitting_class(),
            // the filled joint between two walls
            Shape::Connection(c) if matches!(c.kind, ConnectionKind::Butt | ConnectionKind::Mitre) && c.line.filled() => "IfcElementAssembly",
            Shape::Connection(_) => "IfcRelConnectsElements",
        }
    }

    /// Moves it by `delta` (metres). When its placement origin leaves its tile, it moves to the
    /// tile that holds it now, its coordinates carried over exactly.
    pub fn translate(&mut self, grid: &TileGrid, delta: DVec3) {
        self.shape.translate(delta);
        self.rehome(grid);
    }

    /// Puts it in the tile that holds its placement origin (ADR-0016), if it is not there.
    pub fn rehome(&mut self, grid: &TileGrid) {
        let Some(placement) = self.shape.placement() else { return };
        let home = grid.tile_of(grid.origin(self.tile) + placement);
        if home != self.tile {
            self.shape.translate(grid.offset(self.tile, home));
            self.tile = home;
        }
    }
}

impl Shape {
    pub fn is_wall(&self) -> bool { matches!(self, Self::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) }
    /// A slab with another role (floor, roof, ceiling): the same planar element with another IFC
    /// class, nothing made again. `None` for anything but a slab.
    pub fn with_slab_role(&self, role: SlabRole) -> Option<Shape> {
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) = self else { return None };
        let mut shape = self.clone();
        if let Shape::Planar(PlanarDef { form: PlanarForm::Slab { role: has, .. }, .. }) = &mut shape {
            *has = role;
        }
        Some(shape)
    }

    /// Its base element.
    pub fn base(&self) -> BaseKind {
        match self {
            Shape::Point(_) => BaseKind::Point,
            Shape::Linear(_) => BaseKind::Linear,
            Shape::Planar(_) => BaseKind::Planar,
            Shape::System(_) => BaseKind::System,
            Shape::Connection(_) => BaseKind::Connection,
        }
    }

    /// Its placement origin; a connection has none (it lives in its primary member's tile).
    pub fn placement(&self) -> Option<DVec3> {
        match self {
            Shape::Point(p) => Some(p.at),
            Shape::Linear(l) => Some(l.start),
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, base, .. }, .. }) => Some(start.extend(*base)),
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, .. }, .. }) => outline.first().map(|p| p.extend(*top)),
            Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, shape, .. }, .. }) => match shape {
                StairShape::Run { path, .. } => path.first().map(|p| p.extend(*base)),
                StairShape::Outline { foot, .. } | StairShape::Spiral { foot, .. } => Some(foot.extend(*base)),
            },
            Shape::System(s) => Some(s.start.extend(s.base)),
            Shape::Connection(_) => None,
        }
    }

    /// Moves every coordinate by `delta`.
    pub fn translate(&mut self, delta: DVec3) {
        let flat = delta.truncate();
        match self {
            Shape::Point(p) => p.at += delta,
            Shape::Linear(l) => {
                l.start += delta;
                l.end += delta;
            }
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) => {
                *start += flat;
                *end += flat;
                *base += delta.z;
            }
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, top, .. }, .. }) => {
                outline.iter_mut().chain(holes.iter_mut().flatten()).for_each(|p| *p += flat);
                *top += delta.z;
            }
            Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, shape, .. }, .. }) => {
                shape.points_mut().for_each(|p| *p += flat);
                *base += delta.z;
            }
            Shape::System(s) => {
                s.start += flat;
                s.end += flat;
                // a lying system's outline is in plan; a standing one's is in its own face
                if s.lies() {
                    s.outline.iter_mut().for_each(|p| *p += flat);
                }
                s.base += delta.z;
            }
            Shape::Connection(_) => {}
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod hard_cases;
