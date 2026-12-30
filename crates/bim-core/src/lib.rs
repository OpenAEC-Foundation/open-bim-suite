//! The BIM kernel of Open BIM Suite: geometry in f64 tile frames, and the five base
//! elements from which every BIM object is built: **point**, **linear**, **planar**, **system** and
//! **connection**.
//!
//! Headless: no GUI or GPU, so the app, the MCP server and other OpenAEC tools can use it.
//!
//! The rules it follows come from Open BIM Studio's decision records:
//!
//! - Coordinates are f64 in a local tile frame ([`tile`]). Tile origins lie on whole metres, so a
//!   point moves from one tile frame to another without rounding.
//! - Topological decisions (which side, do two edges cross) use exact predicates
//!   ([`predicates`]), never a plain floating-point comparison.
//! - A construction that cannot be made is refused with a reason ([`Refusal`]). The kernel never
//!   returns a solid it has not checked.
//! - Geometry is derived from element definitions ([`element`]). Solids and meshes are never the
//!   source of truth and never change the definitions.

pub mod bolt;
pub mod boolean;
pub mod cast_in;
#[cfg(test)]
mod chance;
pub mod crossing;
pub mod fire_stop;
pub mod recess;
pub mod void;
pub mod curve;
pub mod datum;
mod delta;
pub mod dormer;
pub mod element;
pub mod exact;
pub mod flow;
pub mod excavation;
pub mod fabricated;
pub mod group;
pub mod join;
pub mod kind_data;
mod joins;
pub mod service_system;
mod line_join;
mod steps;
pub mod massing;
pub mod mesh;
pub mod model;
pub mod nap;
pub mod numbering;
pub mod paint;
pub mod parallel;
pub mod picture;
pub mod options;
pub mod pile;
pub mod predicates;
pub mod profile;
pub mod reinforcement;
pub mod connector;
pub mod precast;
pub mod fitted;
pub mod frame_joints;
pub mod surface;
pub mod silhouette;
pub mod studio;
pub mod solid;
pub mod system;
pub mod ties;
pub mod within;
pub mod tile;
pub mod electric;
pub mod bowed;
pub mod connector_check;
pub mod tilt;

pub use boolean::{boolean, BooleanOp};
pub use cast_in::{CastIn, CastInKind, FaceHit};
pub use recess::Neck;
pub use void::VoidForm;
pub use datum::{Course, GridDef};
pub use group::Group;
pub use element::{Phased, JoinRules, Make, Connector, Fixity, BaseKind, BayPanel, LinearKind, LinearRole, FloorLoad, FloorLoads, OwnGrid, PointRole, Service, StairShape, StairSizes, OpeningKind, SlabRole, Slope, Top, BuildUpDef, ConnectionDef, ConnectionKind, EdgeFinish, EdgePiece, LineJoin, Element, ElementId, LayerDef, LinearDef, Opening, OpeningFraming, PlanarDef, PlanarForm, PointDef, Shape, SystemDef, Division};
pub use kind_data::{BarInfo, LinearData, PileInfo};
pub use joins::{WallFinish, WallJoint, WallJointAt};
pub use mesh::Mesh;
pub use model::{is_block, Insulation, Laid, Model, Part, ServicePort, ServicePorts};
pub use nap::LevelBasis;
pub use profile::{Profile, ProfileDef};
pub use solid::{Axes, Plane, Solid};
pub use system::SystemTypeDef;
pub use tile::{TileGrid, TileKey, TilePoint};

/// Why the kernel refused a construction or an evaluation. Each reason is a fixed English text
/// ([`Refusal::reason`]), so an interface can translate it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A ring of a profile or outline has fewer than three distinct points.
    TooFewPoints,
    /// All points of a ring lie on one line.
    Degenerate,
    /// Two edges of a profile cross or touch where they should not.
    SelfIntersecting,
    /// A hole of a profile does not lie inside its outline, or lies inside another hole.
    HoleOutside,
    /// A length, width, height or thickness is zero, negative or not a number.
    NotPositive,
    /// The two ends of a linear element or a wall are the same point.
    ZeroLength,
    /// An opening does not lie inside its wall, with wall left above it and on both sides.
    OpeningOutside,
    /// Two openings of a wall overlap or touch.
    OpeningsOverlap,
    /// An end plane runs along the member instead of across it.
    EndParallel,
    /// The end planes of a member cross inside it, so nothing of it would be left.
    EndsCross,
    /// A solid failed its own check: an edge without exactly one twin, or no volume.
    NotClosed,
    /// A face of a solid could not be triangulated.
    NotTriangulated,
    /// A connection joins an element that is not in the model.
    Missing,
    /// A connection joins an element that is not linear.
    NotLinear,
    /// A connection joins an element to itself.
    SameMember,
    /// The members of a connection run parallel, so there is no face to stop at.
    Parallel,
    /// The members of a connection do not meet: no end of one lies at the other.
    NotTouching,
    /// The runs go through no wall and no floor without an opening there.
    HasRoom,
    /// The tile size is not a whole number of metres between 1 m and 100 km.
    BadTileSize,
    /// A boolean would leave nothing.
    Empty,
    /// The mark asked for an assembly is empty, or another assembly has it.
    MarkTaken,
    /// A boolean's result could not be put back together as a closed solid.
    BooleanFailed,
    /// An element without a body (a connection) cannot cut or be cut.
    NoBody,
    /// A join of this kind takes two members.
    TwoMembers,
    /// An end plate's bolts do not fit beside the member's profile or along it, or a recess in a
    /// slab or a wall.
    BoltsDoNotFit,
    /// Bars across a joint lie in the concrete on wide slabs, which these floors do not have.
    NoTopping,
    /// A splice takes two members in one line, end to end.
    NotInLine,
    /// Reinforcement is given to a member with a rectangular section.
    NotRectangular,
    /// The bars do not fit beside each other in the section, inside its cover.
    BarsDoNotFit,
    /// A build-up has no layer that is not a cavity.
    NoLayers,
    /// A system would be generated as more parts than [`system::MAX_PARTS`].
    TooManyParts,
    /// A system that is not framed has an opening. (No longer refused: a system on a grid is cut
    /// where an opening lies. Kept so that what names it still reads.)
    OpeningNotFramed,
    /// A frame cannot be split into prefab units short enough, with their joints clear of its
    /// openings.
    NoUnitJoint,
    /// Two building systems are joined only butt or apart, and only when both are framed.
    SystemJoin,
    /// A service run is shorter than its fitting.
    TooShortForFitting,
    /// A sloped roof over an outline that turns inwards.
    NotConvex,
    /// A grid line that is locked (pinned) was to be changed or removed.
    Locked,
    /// Two walls are joined butt, mitre or kept apart.
    WallJoin,
    /// A join leaves a gap and lets the one into the other, which cannot be both.
    GapAndRebate,
    /// What stops would go right through what runs through.
    TooDeep,
    /// A pile was asked of something that is not a pile (a linear element with a type or a number).
    NotPile,
    /// A driving zone was asked of something that is not one (a slab with a zone's values).
    NotZone,
    /// What is drawn in plan was drawn in a section, or anything in an elevation.
    InPlan,
    /// A door or a window in a wall of an opened file that is only a mesh here.
    OfFile,
}

impl Refusal {
    /// The reason, as an English sentence.
    pub fn reason(self) -> &'static str {
        match self {
            Refusal::TooFewPoints => "An outline needs at least three points.",
            Refusal::Degenerate => "All points lie on one line.",
            Refusal::SelfIntersecting => "The outline crosses itself.",
            Refusal::HoleOutside => "A hole lies outside its outline.",
            Refusal::NotPositive => "Sizes must be greater than zero.",
            Refusal::ZeroLength => "Both ends are the same point.",
            Refusal::OpeningOutside => "The opening does not fit in the wall.",
            Refusal::OpeningsOverlap => "Two openings overlap.",
            Refusal::EndParallel => "An end runs along the member.",
            Refusal::EndsCross => "The ends cross inside the member.",
            Refusal::NotClosed => "The solid is not closed.",
            Refusal::NotTriangulated => "A face could not be triangulated.",
            Refusal::Missing => "A joined element is missing.",
            Refusal::NotLinear => "Only linear elements can be joined.",
            Refusal::SameMember => "An element cannot be joined to itself.",
            Refusal::Parallel => "Parallel members cannot be joined.",
            Refusal::NotTouching => "The members do not meet.",
            Refusal::HasRoom => "Nothing to make: these runs go straight through no wall or floor, or there is an opening already.",
            Refusal::BadTileSize => "The tile size must be whole metres, from 1 m to 100 km.",
            Refusal::Empty => "Nothing would be left.",
            Refusal::MarkTaken => "Another assembly has this mark.",
            Refusal::BooleanFailed => "The cut could not be made exactly.",
            Refusal::NoBody => "A connection has no body to cut with.",
            Refusal::TwoMembers => "This join takes two members.",
            Refusal::BoltsDoNotFit => "The bolts or the sizes of the connector do not fit.",
            Refusal::NoTopping => "These bars lie in the concrete on wide slabs: pick a wide slab floor.",
            Refusal::NotInLine => "The members do not lie in one line.",
            Refusal::NotRectangular => "Only a section with square corners takes this reinforcement.",
            Refusal::BarsDoNotFit => "The bars do not fit in the section.",
            Refusal::NoLayers => "A build-up needs a layer that is not a cavity.",
            Refusal::TooManyParts => "A system would have more than 50000 parts.",
            Refusal::OpeningNotFramed => "Only a framed system, such as a timber frame, can have openings.",
            Refusal::NoUnitJoint => "The frame cannot be split into prefab units clear of its openings.",
            Refusal::SystemJoin => "Two framed systems are joined butt or kept apart.",
            Refusal::TooShortForFitting => "A run is too short for the fitting at its end.",
            Refusal::NotConvex => "A sloped roof needs an outline without inward corners: draw each wing as a roof of its own.",
            Refusal::Locked => "The grid line is locked: unlock it to change it.",
            Refusal::WallJoin => "Two walls are joined butt, mitre or kept apart.",
            Refusal::GapAndRebate => "A join has a gap or lets the one into the other, not both.",
            Refusal::TooDeep => "The one that stops would go right through the other.",
            Refusal::NotPile => "That is not a pile.",
            Refusal::NotZone => "That is not a driving zone.",
            Refusal::InPlan => "This is drawn in a floor plan or in 3D.",
            Refusal::OfFile => "This wall belongs to the opened file and cannot be changed here.",
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.reason())
    }
}

impl std::error::Error for Refusal {}

/// Lengths below this (metres) count as zero in metric decisions: two points closer than this are
/// the same point (ADR-0006's linear tolerance).
pub const LINEAR_TOLERANCE: f64 = 1e-6;

/// Whether `v` is a finite number above the linear tolerance.
pub(crate) fn positive(v: f64) -> bool {
    v.is_finite() && v > LINEAR_TOLERANCE
}
