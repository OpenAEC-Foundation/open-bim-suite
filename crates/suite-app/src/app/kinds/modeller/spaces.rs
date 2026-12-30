use bim_core::ElementId;
use glam::DVec2;
use std::collections::BTreeMap;

/// A wall as the spaces see it: its axis in plan and half its thickness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bound {
    pub a: DVec2,
    pub b: DVec2,
    pub half: f64,
    /// How far its layers reach from its axis: a wall that ends against its lining meets it.
    pub reach: f64,
}

/// What is said of a space: it stands at a point, and the space around that point on its level
/// carries it, however its walls move. Without a name the space keeps its number.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Room {
    pub level: Option<String>,
    pub at: [f64; 2],
    pub name: String,
    /// The air it needs brought in and taken out (cubic metres an hour), as the designer says it.
    #[serde(default, skip_serializing_if = "AirNeeded::is_none")]
    pub needs: AirNeeded,
    /// The zone it is in, by its name: the spaces of one zone are weighed together.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub zone: String,
    /// How many people it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<f64>,
    /// What it is for, by the key a regulation gives it (see `bim_nl::air`): that says the air it
    /// needs where the designer does not. Empty: not said.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub usage: String,
    /// The temperature asked for in it (degrees Celsius).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// It is not heated: what lies between it and a heated room loses heat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unheated: bool,
}

impl Room {
    /// Whether nothing is said of it.
    pub fn is_silent(&self) -> bool {
        self.name.is_empty() && self.needs.is_none() && self.zone.is_empty() && self.people.is_none() && self.usage.is_empty() && self.temperature.is_none() && !self.unheated
    }
}

/// What is typed of a space beside its name and its air.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceField {
    Zone,
    People,
    Temperature,
}

/// The air a space needs (cubic metres an hour), where it is said.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirNeeded {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supply: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extract: Option<f64>,
}

impl AirNeeded {
    /// Each way as said here, else as `other` has it.
    pub fn or(self, other: Self) -> Self {
        Self { supply: self.supply.or(other.supply), extract: self.extract.or(other.extract) }
    }

    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// Which way the air goes that is typed of a space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AirWay {
    In,
    Out,
}

/// The air the terminals in a space bring in and take out (cubic metres an hour).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RoomAir {
    pub supplied: f64,
    pub extracted: f64,
}

/// Square metres of wall and of the openings in it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sides {
    /// Without its openings.
    pub wall: f64,
    pub openings: f64,
}

/// How much of a wall closes a space in, and what is behind it there.
#[derive(Debug, Clone, PartialEq)]
pub struct WallSide {
    pub wall: bim_core::ElementId,
    /// The space behind it, by its place in the list; none where there is none (outside).
    pub beyond: Option<usize>,
    pub sides: Sides,
    /// How much of that lies under the ground.
    pub ground: Sides,
    /// Which way the wall looks out of the space, in plan (of length 1).
    pub out: DVec2,
    /// The openings one by one: the door, the window or the opening element that makes it (none:
    /// an opening of the wall's own), and how much of it lies here (square metres).
    pub filled: Vec<(Option<ElementId>, f64)>,
}

/// What of a space lies against the ground, where the project says how high that is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Grounded {
    pub sides: Sides,
    /// Of its floor (square metres).
    pub floor: f64,
}

/// What closes a space in: to the other spaces, and to what is none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Around {
    pub inner: Sides,
    pub outer: Sides,
    /// What lies against the ground, which is then not in what is to no space; none where the
    /// project does not say where the ground is.
    pub ground: Option<Grounded>,
    /// The same per wall that stands at its sides.
    pub walls: Vec<WallSide>,
    /// Of its ceiling and of its floor (square metres): to the spaces over and under it, and to
    /// what is none.
    pub over: [f64; 2],
    pub under: [f64; 2],
}

/// The regions the walls of a level close in: the level (none for the walls on no level), the
/// height the first of its walls stands at, and the outlines.
pub type Regions = (Option<String>, f64, Vec<Vec<DVec2>>);

/// The regions of a model as last found, with what they were found from: a change searches only
/// what it reaches again.
#[derive(Debug, Clone, Default)]
pub struct ClosedIn {
    /// The model they are of.
    pub of: Option<bim_core::Model>,
    /// Its levels by path.
    pub levels: BTreeMap<Option<String>, Storey>,
    pub regions: Vec<Regions>,
    /// How high it is free over the middle of each region, where something lies over it.
    pub free: Vec<Vec<Option<f64>>>,
}

/// What closes rooms in on one level.
#[derive(Debug, Clone, Default)]
pub struct Storey {
    /// The walls and what counts as one, with the height each stands at.
    pub walls: BTreeMap<ElementId, (Bound, f64)>,
    pub groups: Vec<Group>,
}

/// Walls that have nothing to do with those outside `extent` (its lowest and highest corner), and
/// the regions they close in.
#[derive(Debug, Clone)]
pub struct Group {
    pub extent: (DVec2, DVec2),
    pub walls: Vec<ElementId>,
    pub regions: Vec<Vec<DVec2>>,
}
