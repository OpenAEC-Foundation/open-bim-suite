//! The energy model of the rooms: every surface that closes a room in, once, with what is behind
//! it (the outside air, the ground, another room, a room that is not heated), its area measured
//! inside the room without its openings, the way it looks, and how it lets heat through. It is
//! written as IFCX, for a program that works out the heat loss or the energy use: Open Heatloss
//! Studio opens it as a project (`openaec::heatloss::…`), and `openaec::obs::energySurface` says
//! the same for any other.
//!
//! - **Transmittance.** U = 1 / (Rsi + R + Rse), R the layers of the build-up together, each its
//!   thickness by what its material conducts, with the surface resistances of ISO 6946 (table 7).
//!   What is said on a type itself goes first: `ThermalTransmittance` in a property set of its
//!   own, as IFC names it. A door or a window has it from there alone.
//! - **Nothing is filled in.** What the model does not say is named in `missing`, and the model is
//!   `complete` only when nothing is. A surface without a transmittance is written with 0 and a
//!   name that says so: it is there to be filled in, not to be trusted. What is taken to be so is
//!   named in `assumed`.
//! - **It closes.** The surfaces at the sides of a room together are its girth times its height;
//!   what is short of that is named too.
//!
//! - **Frames.** A layer of studs with insulation between them is worked out by the combined method
//!   of ISO 6946: the mean of an upper and a lower limit. How much of it is timber is counted from
//!   the studs, plates and headers the system is made of, not taken from their spacing.
//!
//! - **The ground.** What lies against it loses less than its own transmittance says, for the ground
//!   itself resists. The equivalent transmittance of ISSO 51 and 53 goes along with it, from the
//!   size and the girth of the ground floor and how deep it lies ([`in_ground`]): a calculation
//!   that has none counts the ground for nothing.
//!
//! Not yet: two floors laid on each other as elements of their own (the nearest counts), and
//! losses along the edges of surfaces.

use crate::app::{App, Message};
use crate::spaces::{around, Space, SpacesExt};
use bim_core::{ElementId, Shape};
use bim_library::{HatchKind, Lang};
use bim_nl::air::RoomUse;
use glam::DVec2;
use iced::Task;
use openaec_ui::Language;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The resistance of the air at a surface (m²K/W): inside where heat goes up, level and down, and
/// outside.
const INSIDE_UP: f64 = 0.10;
const INSIDE_LEVEL: f64 = 0.13;
const INSIDE_DOWN: f64 = 0.17;
const OUTSIDE: f64 = 0.04;
/// A face steeper than this counts as upright (radians): heat goes through it within 30 degrees of level.
const STEEP: f64 = std::f64::consts::FRAC_PI_3;
/// The resistance of an air layer that is not ventilated (ISO 6946, table 8), by its thickness (m):
/// where heat goes up, level and down.
const AIR: [(f64, [f64; 3]); 9] = [
    (0.0, [0.0, 0.0, 0.0]),
    (0.005, [0.11, 0.11, 0.11]),
    (0.007, [0.13, 0.13, 0.13]),
    (0.010, [0.15, 0.15, 0.15]),
    (0.015, [0.16, 0.17, 0.17]),
    (0.025, [0.16, 0.18, 0.19]),
    (0.050, [0.16, 0.18, 0.21]),
    (0.100, [0.16, 0.18, 0.22]),
    (0.300, [0.16, 0.18, 0.23]),
];
/// What may be short of the sides of a room before it is named: a part of them, and square metres.
const SHORT: (f64, f64) = (0.01, 0.1);
/// What counts as stone.
const STONE: [HatchKind; 3] = [HatchKind::Brick, HatchKind::SandLime, HatchKind::Concrete];
/// A layer of stone at least this thick makes a surface a heavy one (metres).
const HEAVY: f64 = 0.07;

/// Thinner than this (metres) a layer that does not say how it conducts counts for nothing.
const FOIL: f64 = 0.001;
/// The combined method holds while its upper limit is no more than this times its lower one.
const APART: f64 = 1.5;

/// The definitions of what is written, for a reader that does not follow the import.
const SCHEMAS: &str = include_str!("../data/energy-schemas.json");
const HEATLOSS: &str = "openaec::heatloss::";

/// Which way heat goes through a face when it is colder behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Up,
    Level,
    Down,
}

/// The resistance of an air layer `thickness` metres thick that is not ventilated.
pub fn air_layer(thickness: f64, way: Way) -> f64 {
    let k = match way {
        Way::Up => 0,
        Way::Level => 1,
        Way::Down => 2,
    };
    let above = AIR.iter().position(|(t, _)| *t >= thickness).unwrap_or(AIR.len() - 1).max(1);
    let ((t0, r0), (t1, r1)) = (AIR[above - 1], AIR[above]);
    r0[k] + (r1[k] - r0[k]) * ((thickness - t0) / (t1 - t0)).clamp(0.0, 1.0)
}

/// A layer as heat finds it: the parts of its area, each with what it resists there (m²K/W). One
/// part where it is alike all over.
pub type Sheet = Vec<(f64, f64)>;

/// What `sheets` resist together with the air at their surfaces (`surfaces`: inside and outside
/// together), by the combined method of ISO 6946: the mean of the limit for heat that goes
/// straight through and the one for heat that spreads over every layer. With it how far the two
/// limits lie apart (1: not at all).
pub fn combined(sheets: &[Sheet], surfaces: f64) -> (f64, f64) {
    // every way through: the parts it meets, one of each layer
    let mut ways = vec![(1.0, surfaces)];
    for sheet in sheets {
        ways = ways.iter().flat_map(|(share, r)| sheet.iter().map(move |(part, more)| (share * part, r + more))).collect();
    }
    let upper = 1.0 / ways.iter().map(|(share, r)| share / r).sum::<f64>();
    let lower = surfaces + sheets.iter().map(|sheet| if sheet.iter().any(|(_, r)| *r <= 0.0) { 0.0 } else { 1.0 / sheet.iter().map(|(part, r)| part / r).sum::<f64>() }).sum::<f64>();
    ((upper + lower) / 2.0, upper / lower)
}

/// What the losses along the edges of a surface add to its transmittance, where they are not
/// worked out (ISSO 51, W/(m²K)).
const EDGES: f64 = 0.1;

/// The transmittance of a floor (else a wall) against the ground, the ground with it: of a surface
/// that lets `u` through itself, losses along its edges with it, `depth` metres under the ground, in
/// a building whose ground floor is `ratio` metres twice its area over its girth to the outside
/// (ISSO 53, formula 4.24 and table 4.3; ISSO 51 has the same as figure 4.2).
pub fn in_ground(floor: bool, u: f64, ratio: f64, depth: f64) -> f64 {
    let [a, b, c1, c2, c3, n1, n2, n3, d] = if floor { [0.9671, -7.455, 10.76, 9.773, 0.0265, 0.5532, 0.6027, -0.9296, -0.0203] } else { [0.799, -6.7951, 0.0, 26.586, 0.1523, 0.0, 0.5012, -0.1406, -1.074] };
    let under = b + (c1 + ratio.clamp(2.0, 50.0)).powf(n1) + (c2 + depth.clamp(0.0, 5.0)).powf(n2) + (c3 + u).powf(n3);
    // (outside what the formula is for, it loses what it does without the ground)
    if under <= 1e-9 { u } else { (a / under + d).max(0.1) }
}

/// What is behind a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beyond {
    Outside,
    Ground,
    /// Another room, by its place in the list, and whether it is heated.
    Room(usize, bool),
}

impl Beyond {
    fn name(self) -> &'static str {
        match self {
            Self::Outside => "exterior",
            Self::Ground => "ground",
            Self::Room(_, true) => "adjacent_room",
            Self::Room(_, false) => "unheated_space",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceKind {
    Wall,
    Floor,
    Ceiling,
    Window,
    Door,
    /// A hole with nothing in it.
    Gap,
}

impl FaceKind {
    fn name(self) -> &'static str {
        match self {
            Self::Wall => "wall",
            Self::Floor => "floor",
            Self::Ceiling => "ceiling",
            Self::Window => "window",
            Self::Door => "door",
            Self::Gap => "gap",
        }
    }

    /// The IFC class of what is there, and where heat loss counts it.
    fn class(self) -> (&'static str, &'static str) {
        match self {
            Self::Wall => ("IfcWall", "wall"),
            Self::Floor => ("IfcSlab", "floor"),
            Self::Ceiling => ("IfcRoof", "ceiling"),
            Self::Window => ("IfcWindow", "wall"),
            Self::Door => ("IfcDoor", "wall"),
            Self::Gap => ("IfcOpeningElement", "wall"),
        }
    }
}

/// A surface of a room.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub element: Option<ElementId>,
    pub kind: FaceKind,
    pub beyond: Beyond,
    /// Square metres, inside the room, along its slope, without the openings in it.
    pub area: f64,
    /// Degrees: 90 upright, 0 a flat roof, 180 a floor.
    pub tilt: f64,
    /// Degrees clockwise from true north; none for what lies flat or while the north is not said.
    pub azimuth: Option<f64>,
    /// Of its layers alone, and of the air at both its surfaces (m²K/W).
    pub resistance: Option<f64>,
    pub surfaces: f64,
    /// W/(m²K), and the part of the sun's energy a window lets through.
    pub transmittance: Option<f64>,
    pub solar: Option<f64>,
    /// Against the ground: its transmittance with the ground ([`in_ground`]).
    pub in_ground: Option<f64>,
    /// Its place in [`EnergyModel::constructions`].
    pub construction: Option<usize>,
    pub heavy: bool,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnergyRoom {
    pub space: Space,
    pub level: Option<String>,
    pub faces: Vec<Face>,
}

/// A layer of a construction: its material, its thickness in metres, and what stands in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub material: String,
    pub thickness: f64,
    pub stud: Option<Stud>,
}

/// The members in a layer: their material, their width (metres), and the part of the layer they
/// take, everything that is of them counted.
#[derive(Debug, Clone, PartialEq)]
pub struct Stud {
    pub material: String,
    pub width: f64,
    pub part: f64,
}

/// Layers that lie together, from inside the room out.
#[derive(Debug, Clone, PartialEq)]
pub struct Construction {
    pub name: String,
    pub kind: FaceKind,
    pub heavy: bool,
    pub layers: Vec<Layer>,
}

/// What the model does not say and the sum needs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Missing {
    /// What a material conducts, by its name.
    Conductivity(String),
    /// The transmittance of a type of door or window, or of what stands there.
    Transmittance(String),
    /// A wall, a floor or a roof without layers.
    Layers(String),
    /// Members that lead heat past the insulation so much that no sum by layers holds.
    Bridged(String),
    /// Nothing lies over (else under) a room.
    Cover { room: String, over: bool },
    /// So much of the sides of a room (hundredths of a square metre) is closed by nothing known.
    Sides { room: String, area: u64 },
    Temperature(String),
    Ground,
    North,
}

impl Missing {
    pub fn says(&self, l: Language) -> String {
        let metres = |area: u64| {
            let text = format!("{:.2}", area as f64 / 100.0);
            if l.decimal_comma() { text.replace('.', ",") } else { text }
        };
        match self {
            Self::Conductivity(m) => format!("{}: {m}", l.text("Materiaal zonder warmtegeleiding", "Material that does not say how it conducts")),
            Self::Transmittance(t) => format!("{}: {t}", l.text("Zonder U-waarde (ThermalTransmittance bij het type)", "Without a U-value (ThermalTransmittance with the type)")),
            Self::Layers(e) => format!("{}: {e}", l.text("Opbouw zonder rekenbare lagen", "Build-up without layers to reckon with")),
            Self::Bridged(e) => format!("{}: {e}", l.text("Stijlen of profielen die te veel warmte doorlaten om per laag te rekenen: geef de U-waarde bij het type", "Members that lead too much heat to reckon by layers: say the U-value with the type")),
            Self::Cover { room, over: true } => format!("{}: {room}", l.text("Er ligt geen plafond, vloer of dak boven", "No ceiling, floor or roof lies over")),
            Self::Cover { room, over: false } => format!("{}: {room}", l.text("Er ligt geen vloer onder", "No floor lies under")),
            Self::Sides { room, area } => format!("{} {room}: {} m²", l.text("Niet dichtgezet door iets bekends, in", "Closed by nothing known, in"), metres(*area)),
            Self::Temperature(room) => format!("{}: {room}", l.text("Ruimte zonder gevraagde temperatuur of gebruik", "Room without a temperature or a use")),
            Self::Ground => l.text("Hoe hoog het maaiveld ligt (tabblad Levels)", "How high the ground lies (the Levels tab)").into(),
            Self::North => l.text("Waar het noorden is", "Where north is").into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EnergyModel {
    pub rooms: Vec<EnergyRoom>,
    pub constructions: Vec<Construction>,
    /// Degrees anticlockwise from the y axis.
    pub north: Option<f64>,
    pub missing: BTreeSet<Missing>,
    /// Whether a cavity was taken as an air layer that is not ventilated, and whether what lies
    /// outside a ventilated space (tiles, cladding on battens) was left out.
    pub cavities: bool,
    pub tiles: bool,
    /// The part of each layer that its members take, by the system: counted once.
    counted: BTreeMap<ElementId, Vec<f64>>,
}

impl EnergyModel {
    pub fn complete(&self) -> bool {
        self.missing.is_empty()
    }

    /// The heat that goes through the faces of room `k` a degree of difference (W/K), by what is
    /// behind them.
    pub fn loss(&self, k: usize) -> BTreeMap<&'static str, f64> {
        let mut out = BTreeMap::new();
        for face in &self.rooms[k].faces {
            *out.entry(face.beyond.name()).or_insert(0.0) += face.area * face.transmittance.unwrap_or(0.0);
        }
        out
    }
}

/// The number a property starts with: "1.1 W/(m²K)", "1,1".
fn leading(value: &str) -> Option<f64> {
    let text = value.trim().replace(',', ".");
    let end = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    text[..end].parse().ok().filter(|v: &f64| v.is_finite() && *v > 0.0)
}

/// The wind direction `azimuth` looks in.
fn compass(azimuth: f64) -> &'static str {
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][(azimuth / 45.0).round() as usize % 8]
}

/// What the layers of an element come to, seen from one side.
pub struct Built {
    /// Its layers as heat finds them; none while one of them does not say how it conducts.
    sheets: Option<Vec<Sheet>>,
    /// Said on the type: it goes before what follows from the layers.
    said: Option<f64>,
    layers: Vec<Layer>,
    heavy: bool,
    /// The air moves behind its outer face (under tiles, behind cladding on battens).
    airy: bool,
    name: String,
}

/// One layer of a system, from its exterior in.
struct Stratum<'a> {
    offset: f64,
    depth: f64,
    /// The width of its members, how far apart they stand, how deep they are, and their material.
    members: Option<(f64, f64, f64, &'a str)>,
    panel: (f64, &'a str),
    lapped: bool,
}

fn strata(s: &bim_core::SystemDef) -> Vec<Stratum<'_>> {
    let Some(t) = &s.system_type else { return Vec::new() };
    let own = Stratum { offset: 0.0, depth: s.member.y.max(s.panel), members: (s.member.x > 0.0).then_some((s.member.x, s.spacing.x, s.member.y, t.member_material.as_str())), panel: (s.panel, &t.panel_material), lapped: false };
    let mut all: Vec<Stratum> = std::iter::once(own)
        .chain(t.layers.iter().map(|l| Stratum { offset: l.offset, depth: l.depth(), members: l.members.as_ref().map(|m| (m.width, l.grid.bay, m.depth, m.material.as_str())), panel: (l.panels.thickness, &l.panels.material), lapped: l.lapped }))
        .collect();
    all.sort_by(|a, b| b.offset.total_cmp(&a.offset));
    all
}

/// The part of each of the `strata` of `s` that its members take, counted from the parts it is
/// made of; where those cannot be made, from their width and their spacing.
fn shares(s: &bim_core::SystemDef, strata: &[Stratum]) -> Vec<f64> {
    // (one that slopes is counted lying level: its parts are the same)
    let level = bim_core::SystemDef { pitch: 0.0, ..s.clone() };
    let parts = bim_core::system::parts(&level).unwrap_or_default();
    let right = -(level.end - level.start).normalize_or_zero().perp();
    let top = level.base;
    let highest = strata.iter().map(|l| l.offset + l.depth / 2.0).fold(0.0, f64::max);
    // how far each part lies across the face, its material and its volume
    let lie: Vec<(f64, &str, f64)> = parts
        .iter()
        .filter_map(|p| {
            let at = &p.solid.positions;
            let across = |q: &glam::DVec3| if level.lies() { q.z - top + highest } else { (q.truncate() - level.start).dot(right) };
            let (lo, hi) = at.iter().map(across).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            Some(((lo + hi) / 2.0, p.material.as_deref()?, p.solid.volume()))
        })
        .collect();
    let of = |layer: &Stratum| {
        let Some((width, spacing, depth, material)) = layer.members else { return 0.0 };
        let nominal = (width / spacing).clamp(0.0, 1.0);
        let here = |what: &str| -> f64 { lie.iter().filter(|(at, m, _)| *m == what && (at - layer.offset).abs() < layer.depth / 2.0).map(|(_, _, v)| v).sum() };
        let (members, panels) = (here(material) / depth, if layer.panel.0 > 0.0 { here(layer.panel.1) / layer.panel.0 } else { 0.0 });
        if members > 0.0 && panels > 0.0 && material != layer.panel.1 { members / (members + panels) } else { nominal }
    };
    strata.iter().map(of).collect()
}

#[easy_ext::ext(EnergyExt)]
pub impl App {
    /// What a type says of itself under `name`, in a property set of its own.
    fn said_on_type(&self, path: &str, name: &str) -> Option<f64> {
        self.library.property_sets(path).iter().flat_map(|set| &set.properties).filter(|p| p.name.eq_ignore_ascii_case(name)).find_map(|p| leading(&p.value))
    }

    fn material_name(&self, key: &str) -> String {
        self.library.material(key).map_or_else(|| key.to_string(), |m| m.name(tongue()).to_string())
    }

    /// What `thickness` metres of material `key` resist, heat going `way` through it; a cavity as an
    /// air layer. None, and named in `model`, where the material does not say how it conducts.
    fn resists(&self, key: &str, thickness: f64, cavity: bool, way: Way, said: bool, model: &mut EnergyModel) -> Option<f64> {
        let conducts = self.library.physics(key).and_then(|(physics, _)| physics.resistance(thickness));
        let here = conducts.or_else(|| {
            model.cavities |= cavity;
            // (a foil that says nothing resists next to nothing)
            if cavity { Some(air_layer(thickness, way)) } else { (thickness < FOIL).then_some(0.0) }
        });
        if here.is_none() && !said {
            model.missing.insert(Missing::Conductivity(self.material_name(key)));
        }
        here
    }

    fn hatched(&self, key: &str, kinds: &[HatchKind]) -> bool {
        self.library.material(key).is_some_and(|m| kinds.contains(&m.hatch))
    }

    /// The layers of element `id` as heat going `way` through it finds them. `turned`: the room lies
    /// at the side its layers start from.
    fn built(&self, id: ElementId, way: Way, turned: bool, model: &mut EnergyModel) -> Built {
        let e = self.modeller.model.get(id);
        let element = e.map_or_else(String::new, |e| e.name.clone());
        match e.map(|e| &e.shape) {
            Some(Shape::System(s)) => return self.built_system(id, s, element, way, turned, model),
            Some(Shape::Planar(p)) if p.build_up.as_ref().is_some_and(|b| !b.layers.is_empty()) => {}
            _ => {
                model.missing.insert(Missing::Layers(element.clone()));
                return Built { sheets: None, said: None, layers: Vec::new(), heavy: false, airy: false, name: element };
            }
        }
        let Some(Shape::Planar(bim_core::PlanarDef { build_up: Some(build), .. })) = e.map(|e| &e.shape) else { unreachable!("a planar element with layers") };
        let said = self.said_on_type(&bim_library::ifcx::buildup_path(&build.id), "ThermalTransmittance");
        let mut sheets = Some(Vec::new());
        let mut heavy = false;
        for layer in &build.layers {
            let here = self.resists(&layer.material, layer.thickness, layer.cavity, way, said.is_some(), model);
            sheets = sheets.zip(here).map(|(mut all, r)| {
                all.push(vec![(1.0, r)]);
                all
            });
            heavy |= layer.thickness >= HEAVY && self.hatched(&layer.material, &STONE);
        }
        let mut layers: Vec<Layer> = build.layers.iter().map(|l| Layer { material: l.material.clone(), thickness: l.thickness, stud: None }).collect();
        // (they are kept from the outside in, and from the top down)
        if !turned {
            layers.reverse();
        }
        let named = self.library.buildup(&build.id).and_then(|b| b.name.clone());
        let name = named.unwrap_or_else(|| build.layers.iter().map(|l| format!("{} {:.0}", self.material_name(&l.material), l.thickness * 1000.0)).collect::<Vec<_>>().join(" | "));
        Built { sheets, said, layers, heavy, airy: false, name }
    }

    /// The same of a framed system: its studs and what lies between them side by side in a layer.
    fn built_system(&self, id: ElementId, s: &bim_core::SystemDef, element: String, way: Way, turned: bool, model: &mut EnergyModel) -> Built {
        let said = s.system_type.as_ref().and_then(|t| self.said_on_type(&bim_library::ifcx::system_type_path(&t.id), "ThermalTransmittance"));
        let mut strata = strata(s);
        // (the frame of a curtain wall is no layer: its maker says what the whole lets through)
        if strata.is_empty() || s.group() == bim_library::system::SystemGroup::CurtainWall {
            if said.is_none() {
                model.missing.insert(Missing::Layers(element.clone()));
            }
            return Built { sheets: None, said, layers: Vec::new(), heavy: false, airy: false, name: element };
        }
        let mut shares = match model.counted.get(&id) {
            Some(shares) => shares.clone(),
            None => {
                let counted = shares(s, &strata);
                model.counted.insert(id, counted.clone());
                counted
            }
        };
        let is_air = |key: &str| self.hatched(key, &[HatchKind::Air]);
        // on battens, and under tiles and slates, the air moves: from the space they make out
        // nothing counts (ISO 6946, a well ventilated air layer)
        let open = |l: &Stratum| is_air(l.panel.1) || l.panel.0 <= 0.0;
        let warm = strata.iter().position(|l| self.hatched(l.panel.1, &[HatchKind::Insulation])).unwrap_or(strata.len());
        let last = strata[..warm].iter().rposition(|l| l.lapped || (open(l) && l.members.is_some()));
        let airy = last.is_some();
        if let Some(last) = last {
            let gone = last + 1 + strata[last + 1..warm].iter().take_while(|l| open(l)).count();
            strata.drain(..gone);
            shares.drain(..gone);
            model.tiles = true;
        }
        let gauge = s.system_type.as_ref().is_some_and(|t| t.gauge.is_some());
        let mut sheets = Some(Vec::new());
        let mut layers = Vec::new();
        let (mut heavy, mut metal) = (false, gauge);
        for (layer, share) in strata.iter().zip(&shares) {
            let mut sheet = Vec::new();
            let mut whole = true;
            let mut put = |part: f64, r: Option<f64>| match r {
                Some(r) => sheet.push((part, r)),
                None => whole = false,
            };
            let left = |thick: f64| if layer.depth - thick > 1e-6 { air_layer(layer.depth - thick, way) } else { 0.0 };
            if let Some((_, _, depth, material)) = layer.members.filter(|_| *share > 0.0) {
                put(*share, self.resists(material, depth, false, way, said.is_some(), model).map(|r| r + left(depth)));
                metal |= self.hatched(material, &[HatchKind::Steel]) && self.hatched(layer.panel.1, &[HatchKind::Insulation]);
            }
            if *share < 1.0 {
                let (thick, material) = layer.panel;
                let of = if thick > 0.0 { self.resists(material, thick, is_air(material), way, said.is_some(), model) } else { Some(0.0) };
                put(1.0 - share, of.map(|r| r + left(thick)));
            }
            sheets = sheets.filter(|_| whole).map(|mut all: Vec<Sheet>| {
                all.push(sheet);
                all
            });
            heavy |= layer.depth >= HEAVY && self.hatched(layer.panel.1, &STONE);
            let stud = layer.members.filter(|_| *share > 0.0).map(|(width, _, _, material)| Stud { material: material.to_string(), width, part: *share });
            layers.push(Layer { material: layer.panel.1.to_string(), thickness: layer.depth, stud });
        }
        if !turned {
            layers.reverse();
        }
        let surfaces = 2.0 * INSIDE_LEVEL;
        if said.is_none() && sheets.as_ref().is_some_and(|all| metal || combined(all, surfaces).1 > APART) {
            model.missing.insert(Missing::Bridged(element.clone()));
            sheets = None;
        }
        let of_type = s.system_type.as_ref().and_then(|t| self.library.system_type(&t.id)).map(|t| t.id.clone());
        let of_type = of_type.and_then(|id| self.library.system_name(&id, tongue()));
        Built { sheets, said, layers, heavy, airy, name: of_type.unwrap_or(element) }
    }

    /// The energy model of the rooms the modelled walls close in.
    fn energy_model(&self) -> EnergyModel {
        let spaces = self.spaces();
        let ground = self.document.ground_height();
        let mut out = EnergyModel { north: self.models.iter().find_map(|m| crate::app::common::origin::true_north(&m.model.project.info)), ..Default::default() };
        if spaces.is_empty() {
            return out;
        }
        if ground.is_none() {
            out.missing.insert(Missing::Ground);
        }
        if out.north.is_none() {
            out.missing.insert(Missing::North);
        }
        // the way `side` looks, clockwise from north
        let north = out.north;
        let looks = |side: DVec2| north.filter(|_| side != DVec2::ZERO).map(|north| (side.x.atan2(side.y).to_degrees() + north).rem_euclid(360.0));
        let behind = |k: Option<usize>| k.map_or(Beyond::Outside, |k| Beyond::Room(k, !spaces[k].unheated));
        for (k, (space, around)) in spaces.iter().zip(self.sides_of_spaces()).enumerate() {
            let mut faces = Vec::new();
            for side in &around.walls {
                // (inside a wall its layers run to its interior face: a room at its other side has
                // them the other way round)
                let turned = self.exterior_side(side.wall).is_some_and(|exterior| exterior.dot(side.out) < 0.0);
                let built = self.built(side.wall, Way::Level, turned, &mut out);
                for (beyond, area) in [(behind(side.beyond), side.sides.wall - side.ground.wall), (Beyond::Ground, side.ground.wall)] {
                    self.put_face(&mut faces, &mut out, FaceKind::Wall, Some(side.wall), beyond, area, (90.0, looks(side.out)), &built, INSIDE_LEVEL);
                }
                for (by, area) in &side.filled {
                    let face = self.filled_face(*by, behind(side.beyond), *area, looks(side.out), &mut out);
                    faces.push(face);
                }
            }
            for over in [true, false] {
                for lid in around::lids(&self.modeller.model, &spaces, k, over) {
                    let on_ground = !over && lid.beyond.is_none() && around::on_ground(space, ground) == Some(true);
                    let beyond = if on_ground { Beyond::Ground } else { behind(lid.beyond) };
                    let steep = lid.slope >= STEEP;
                    let way = match (steep, over) {
                        (true, _) => Way::Level,
                        (false, true) => Way::Up,
                        (false, false) => Way::Down,
                    };
                    let built = match lid.element {
                        Some(id) => self.built(id, way, !over, &mut out),
                        None => {
                            out.missing.insert(Missing::Cover { room: space.name.clone(), over });
                            Built { sheets: None, said: None, layers: Vec::new(), heavy: false, airy: false, name: String::new() }
                        }
                    };
                    let inside = match way {
                        Way::Up => INSIDE_UP,
                        Way::Level => INSIDE_LEVEL,
                        Way::Down => INSIDE_DOWN,
                    };
                    let (kind, tilt) = if over { (FaceKind::Ceiling, lid.slope.to_degrees()) } else { (FaceKind::Floor, 180.0 - lid.slope.to_degrees()) };
                    self.put_face(&mut faces, &mut out, kind, lid.element, beyond, lid.area, (tilt, looks(lid.falls)), &built, inside);
                }
            }
            let girth: f64 = space.outline.iter().zip(space.outline.iter().cycle().skip(1)).map(|(a, b)| a.distance(*b)).sum();
            let closed: f64 = around.walls.iter().map(|w| w.sides.wall + w.sides.openings).sum();
            let short = girth * space.height - closed;
            if short > (SHORT.0 * girth * space.height).max(SHORT.1) {
                out.missing.insert(Missing::Sides { room: space.name.clone(), area: (short * 100.0).round() as u64 });
            }
            if !space.unheated && space.temperature.is_none() && heat_use(space) == "custom" {
                out.missing.insert(Missing::Temperature(space.name.clone()));
            }
            let level = space.level.as_deref().and_then(|l| self.document.level(l)).map(|l| l.name.clone());
            out.rooms.push(EnergyRoom { space: space.clone(), level, faces });
        }
        // the ground floor as one: its area, and how long its walls to the outside are
        let ground = ground.unwrap_or(0.0);
        let low = |r: &&EnergyRoom| r.faces.iter().any(|f| f.kind == FaceKind::Floor && f.beyond == Beyond::Ground);
        let (area, girth) = out.rooms.iter().filter(low).fold((0.0, 0.0), |(area, girth), r| {
            let outer: f64 = r.faces.iter().filter(|f| !matches!(f.kind, FaceKind::Floor | FaceKind::Ceiling) && !matches!(f.beyond, Beyond::Room(..))).map(|f| f.area).sum();
            (area + r.space.area, girth + outer / r.space.height)
        });
        let ratio = if girth > 0.0 { 2.0 * area / girth } else { f64::INFINITY };
        for room in &mut out.rooms {
            let depth = ground - room.space.z;
            for face in room.faces.iter_mut().filter(|f| f.beyond == Beyond::Ground) {
                face.in_ground = face.transmittance.map(|u| in_ground(face.kind == FaceKind::Floor, u + EDGES, ratio, depth));
            }
        }
        out
    }

    /// The side of wall `id` its layers start at, in plan: its exterior, on the right walking from
    /// its start to its end.
    fn exterior_side(&self, id: ElementId) -> Option<DVec2> {
        match &self.modeller.model.get(id)?.shape {
            Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start, end, .. }, .. }) => Some(-(*end - *start).normalize_or_zero().perp()),
            _ => None,
        }
    }

    /// Adds a face of layers, its transmittance worked out with the air at its surfaces.
    #[allow(clippy::too_many_arguments)]
    fn put_face(&self, faces: &mut Vec<Face>, model: &mut EnergyModel, kind: FaceKind, element: Option<ElementId>, beyond: Beyond, area: f64, (tilt, azimuth): (f64, Option<f64>), built: &Built, inside: f64) {
        if area < 0.005 {
            return;
        }
        let surfaces = match beyond {
            // (where the air moves behind the outer face it is as still there as inside)
            Beyond::Outside if built.airy => 2.0 * inside,
            Beyond::Outside => inside + OUTSIDE,
            Beyond::Ground => inside,
            // which way heat goes between two rooms is not known beforehand: both count as level, so
            // that a floor is the same from above and from below
            Beyond::Room(..) => 2.0 * INSIDE_LEVEL,
        };
        let construction = (!built.layers.is_empty()).then(|| {
            let of = Construction { name: built.name.clone(), kind, heavy: built.heavy, layers: built.layers.clone() };
            model.constructions.iter().position(|c| *c == of).unwrap_or_else(|| {
                model.constructions.push(of);
                model.constructions.len() - 1
            })
        });
        let resistance = built.sheets.as_ref().map(|sheets| combined(sheets, surfaces).0 - surfaces);
        let transmittance = built.said.or_else(|| resistance.map(|r| 1.0 / (r + surfaces)));
        faces.push(Face { element, kind, beyond, area, tilt, azimuth, resistance, surfaces, transmittance, solar: None, in_ground: None, construction, heavy: built.heavy, name: built.name.clone() });
    }

    /// The face of a door, a window or a hole in a wall.
    fn filled_face(&self, by: Option<ElementId>, beyond: Beyond, area: f64, azimuth: Option<f64>, model: &mut EnergyModel) -> Face {
        let e = by.and_then(|id| self.modeller.model.get(id));
        let kind = match e.map(|e| &e.shape) {
            Some(Shape::Point(p)) => match p.opening {
                Some(bim_core::OpeningKind::Door) => FaceKind::Door,
                Some(bim_core::OpeningKind::Window) => FaceKind::Window,
                _ => FaceKind::Gap,
            },
            _ => FaceKind::Gap,
        };
        let of = e.and_then(|e| e.object_type.as_deref());
        let named = of.and_then(|t| self.library.object_type(t)).map(|t| t.name(tongue()).to_string());
        let name = named.or_else(|| e.map(|e| e.name.clone())).unwrap_or_else(|| crate::app::generated_language().text("Sparing", "Opening").to_string());
        let says = |what: &str| of.and_then(|t| self.said_on_type(&bim_library::object::path(t), what));
        let transmittance = says("ThermalTransmittance");
        if transmittance.is_none() {
            model.missing.insert(Missing::Transmittance(name.clone()));
        }
        let solar = (kind == FaceKind::Window).then(|| says("SolarHeatGainTransmittance")).flatten();
        let surfaces = if beyond == Beyond::Outside { INSIDE_LEVEL + OUTSIDE } else { 2.0 * INSIDE_LEVEL };
        Face { element: by, kind, beyond, area, tilt: 90.0, azimuth, resistance: None, surfaces, transmittance, solar, in_ground: None, construction: None, heavy: false, name }
    }

    /// The energy model as the text of an IFCX file.
    fn energy_text(&self, model: &EnergyModel, title: &str) -> String {
        let l = crate::app::generated_language();
        let id = |what: String| bim_library::uuid(&format!("energy/{title}/{what}"));
        let round = |v: f64| (v * 10_000.0).round() / 10_000.0;
        let class = |code: &str| json!({ "code": code, "uri": format!("https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4.3/class/{code}") });
        let mut nodes: Vec<Value> = Vec::new();
        let (root, home) = (id("project".into()), id("building".into()));
        let room = |k: usize| id(format!("room/{k}"));
        let construction = |k: usize| id(format!("construction/{k}"));
        let materials: BTreeSet<&str> = model.constructions.iter().flat_map(|c| &c.layers).flat_map(|l| std::iter::once(l.material.as_str()).chain(l.stud.as_ref().map(|s| s.material.as_str()))).collect();
        let material = |key: &str| bim_library::ifcx::material_path(key);
        let under = |paths: Vec<String>| Value::Object(paths.into_iter().map(|p| (p.clone(), Value::String(p))).collect::<Map<_, _>>());
        let missing: Vec<String> = model.missing.iter().map(|m| m.says(l)).collect();
        let mut assumed = vec![l.text("Overgangsweerstanden volgens ISO 6946", "Surface resistances after ISO 6946").to_string()];
        // (the calculation asks for these of every room and material)
        assumed.push(l.text("Beginwaarden om te controleren: verwarming met radiatoren, en dampweerstandsgetal 1 waar een materiaal er geen heeft", "Values to start from, to be checked: heating by radiators, and a vapour resistance factor of 1 where a material has none").into());
        if model.cavities {
            assumed.push(l.text("Een spouw telt als niet-geventileerde luchtlaag", "A cavity counts as an air layer that is not ventilated").into());
        }
        if model.tiles {
            assumed.push(l.text("Achter bekleding op latten en onder pannen beweegt de lucht: wat daarbuiten ligt telt niet mee", "Behind cladding on battens and under tiles the air moves: what lies outside that does not count").into());
        }
        if model.rooms.iter().any(|r| r.faces.iter().any(|f| f.in_ground.is_some())) {
            assumed.push(l.text("Verlies naar de grond met een toeslag van 0,1 W/(m²K) voor de randen, en met het volle temperatuurverschil: dat is aan de hoge kant tot de grondtemperatuur is ingevuld", "Loss to the ground with 0.1 W/(m²K) added for the edges, and with the whole difference in temperature: that is on the high side until the temperature of the ground is filled in").into());
        }
        // for a building where no room is one of a dwelling the other standard
        let uses: Vec<RoomUse> = model.rooms.iter().filter_map(|r| RoomUse::of_key(&r.space.usage)).filter(|u| !matches!(u, RoomUse::Toilet | RoomUse::Bathroom)).collect();
        let dwelling = uses.is_empty() || uses.iter().any(|u| u.per_person().is_none());
        let mut said = json!({ "complete": model.complete(), "missing": missing, "assumed": assumed });
        if let Some(north) = model.north {
            said["trueNorth"] = json!(round(north));
        }
        let below = std::iter::once(home.clone()).chain((0..model.constructions.len()).map(construction)).chain(materials.iter().map(|m| material(m))).collect();
        nodes.push(json!({ "path": root, "children": under(below), "attributes": {
            "bsi::ifc::class": class("IfcProject"), "bsi::ifc::prop::Name": title, "openaec::project::metadata": { "name": title },
            format!("{HEATLOSS}project"): { "norm": if dwelling { "isso51" } else { "isso53" } },
            "openaec::obs::energyModel": said,
        } }));
        nodes.push(json!({ "path": home, "children": under((0..model.rooms.len()).map(room).collect()), "attributes": { "bsi::ifc::class": class("IfcBuilding"), "bsi::ifc::prop::Name": title } }));
        for (k, r) in model.rooms.iter().enumerate() {
            let s = &r.space;
            let mut heat = json!({ "function": heat_use(s), "heating_system": "radiator_ht" });
            if let Some(temperature) = s.temperature {
                heat["custom_temperature"] = json!(temperature);
            }
            // (the air of a room in cubic decimetres a second)
            if let Some(air) = s.needs.supply.into_iter().chain(s.needs.extract).reduce(f64::max) {
                heat["ventilation_rate"] = json!(round(air / 3.6));
            }
            nodes.push(json!({ "path": room(k), "children": under((0..r.faces.len()).map(|f| id(format!("room/{k}/{f}"))).collect()), "attributes": {
                "bsi::ifc::class": class("IfcSpace"), "bsi::ifc::prop::Name": s.name, "bsi::ifc::prop::NetFloorArea": round(s.area), "bsi::ifc::prop::Height": round(s.height), "bsi::ifc::prop::NetVolume": round(s.area * s.height),
                format!("{HEATLOSS}room"): heat,
            } }));
            for (f, face) in r.faces.iter().enumerate() {
                let (kind, position) = face.kind.class();
                let lacks = face.transmittance.is_none();
                let name = if lacks { format!("{} ({})", if face.name.is_empty() { l.text("niet gemodelleerd", "not modelled") } else { &face.name }, l.text("U-waarde ontbreekt", "U-value missing")) } else { face.name.clone() };
                let mut element = json!({
                    "area": round(face.area), "u_value": round(face.transmittance.unwrap_or(0.0)), "boundary_type": face.beyond.name(),
                    "material_type": if face.heavy { "masonry" } else { "non_masonry" }, "vertical_position": position,
                });
                let mut surface = json!({ "kind": face.kind.name(), "beyond": face.beyond.name(), "area": round(face.area), "tilt": round(face.tilt), "surfaceResistance": round(face.surfaces) });
                if let Beyond::Room(other, _) = face.beyond {
                    element["adjacent_room_id"] = json!(room(other));
                    surface["room"] = json!(room(other));
                }
                if let Some(u) = face.in_ground {
                    element["ground_params"] = json!({ "u_equivalent": round(u) });
                    surface["groundTransmittance"] = json!(round(u));
                }
                if let Some(of) = face.construction {
                    element["project_construction_id"] = json!(construction(of));
                    surface["construction"] = json!(construction(of));
                }
                let figures = [("azimuth", face.azimuth), ("resistance", face.resistance), ("transmittance", face.transmittance), ("solarTransmittance", face.solar)];
                figures.into_iter().filter_map(|(name, v)| Some((name, v?))).for_each(|(name, v)| surface[name] = json!(round(v)));
                if let Some(azimuth) = face.azimuth {
                    surface["compass"] = json!(compass(azimuth));
                }
                if let Some(id) = face.element {
                    surface["element"] = json!(id.0);
                }
                nodes.push(json!({ "path": id(format!("room/{k}/{f}")), "attributes": {
                    "bsi::ifc::class": class(kind), "bsi::ifc::prop::Name": name, format!("{HEATLOSS}element"): element, "openaec::obs::energySurface": surface,
                } }));
            }
        }
        for (k, c) in model.constructions.iter().enumerate() {
            let (kind, position) = c.kind.class();
            let group = match c.kind {
                FaceKind::Floor => "vloeren_plafonds",
                FaceKind::Ceiling => "daken",
                _ => "wanden",
            };
            let layers: Vec<Value> = c.layers.iter().map(|layer| {
                let mut of = json!({ "materialId": material(&layer.material), "thickness": round(layer.thickness * 1000.0) });
                // (the spacing at which studs of this width take the part they do here, plates and headers with them)
                if let Some(stud) = &layer.stud {
                    of["stud"] = json!({ "materialId": material(&stud.material), "width": round(stud.width * 1000.0), "spacing": round(stud.width * 1000.0 / stud.part) });
                }
                of
            }).collect();
            nodes.push(json!({ "path": construction(k), "attributes": {
                "bsi::ifc::class": class(&format!("{kind}Type")), "bsi::ifc::prop::Name": c.name,
                format!("{HEATLOSS}construction"): { "category": group, "materialType": if c.heavy { "masonry" } else { "non_masonry" }, "verticalPosition": position },
                format!("{HEATLOSS}layers"): layers,
            } }));
        }
        for key in materials {
            let physics = self.library.physics(key).map(|(p, _)| p).unwrap_or_default();
            let mut of = json!({ "category": "overig", "mu": physics.vapour_resistance.unwrap_or(1.0), "keywords": [] });
            for (name, v) in [("lambda", physics.conductivity), ("rho", physics.density)] {
                if let Some(v) = v {
                    of[name] = json!(v);
                }
            }
            nodes.push(json!({ "path": material(key), "attributes": { "bsi::ifc::class": class("IfcMaterial"), "bsi::ifc::prop::Name": self.material_name(key), format!("{HEATLOSS}material"): of } }));
        }
        let schemas: Value = serde_json::from_str(SCHEMAS).unwrap_or_default();
        let file = json!({
            "header": { "id": root, "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "openaecSchema": bim_library::schema::RELEASE, "author": "", "timestamp": crate::export::ifcx::timestamp() },
            "imports": [bim_library::schema::import()], "schemas": schemas, "data": nodes,
        });
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }

    /// What the open project is called in its energy model.
    fn energy_title(&self) -> String {
        self.model.as_ref().and_then(|m| Some(m.path.file_stem()?.to_string_lossy().into_owned())).unwrap_or_else(|| "Model".into())
    }

    /// The command `energy.model`: what each room loses by what is behind its surfaces, what the
    /// model does not say, and the IFCX file where `path` says.
    fn energy_command(&self, args: &Value) -> Result<Value, String> {
        let model = self.energy_model();
        if model.rooms.is_empty() {
            return Err("there are no rooms: the energy model is made of the rooms that modelled walls close in".into());
        }
        let l = args.get("language").and_then(Value::as_str).and_then(Language::from_code).unwrap_or_else(crate::app::generated_language);
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        let rooms: Vec<Value> = model.rooms.iter().enumerate().map(|(k, r)| {
            let loss: Map<String, Value> = model.loss(k).into_iter().map(|(name, v)| (name.into(), json!(round(v)))).collect();
            json!({ "name": r.space.name, "level": r.level, "area": round(r.space.area), "volume": round(r.space.area * r.space.height), "heated": !r.space.unheated, "surfaces": r.faces.len(), "loss": loss })
        }).collect();
        let mut answer = json!({ "complete": model.complete(), "missing": model.missing.iter().map(|m| m.says(l)).collect::<Vec<_>>(), "units": "m², m³, W/K", "rooms": rooms });
        let Some(path) = args.get("path").and_then(Value::as_str).filter(|p| !p.trim().is_empty()) else { return Ok(answer) };
        if cfg!(target_arch = "wasm32") {
            return Err("a browser has no files to write to: use Export the energy model".into());
        }
        let path = std::path::Path::new(path);
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ifcx")) {
            return Err("the energy model is IFCX: give a path that ends in .ifcx".into());
        }
        if path.exists() && args.get("overwrite").and_then(Value::as_bool) != Some(true) {
            return Err(format!("{} is there already: pass overwrite: true to write over it", path.display()));
        }
        std::fs::write(path, self.energy_text(&model, &self.energy_title())).map_err(|e| format!("{}: {e}", path.display()))?;
        answer["saved"] = json!(path.display().to_string());
        Ok(answer)
    }

    /// Saves the energy model where the dialog says. What it lacks is in the name it proposes, so
    /// that nobody takes one that is not complete for one that is.
    fn save_energy_model(&mut self) -> Task<Message> {
        let l = crate::app::generated_language();
        let model = self.energy_model();
        if model.rooms.is_empty() {
            self.status = crate::app::Status::Error(l.text("Er zijn geen ruimten: het energiemodel bestaat uit de ruimten die gemodelleerde wanden insluiten", "There are no rooms: the energy model is made of the rooms that modelled walls close in").to_string());
            return Task::none();
        }
        let title = self.energy_title();
        let lacks = if model.complete() { String::new() } else { format!(" ({})", l.text("niet compleet", "not complete")) };
        let name = format!("{title} {}{lacks}.ifcx", l.text("energiemodel", "energy model"));
        self.save_made(name, self.energy_text(&model, &title).into_bytes(), ("IFCX", "ifcx"), "application/json")
    }
}

/// The language names are written in.
fn tongue() -> Lang {
    if crate::app::generated_language() == Language::Dutch { Lang::Nl } else { Lang::En }
}

/// What a room is for, by the names a calculation of the heat loss has for it.
fn heat_use(space: &Space) -> &'static str {
    match RoomUse::of_key(&space.usage) {
        _ if space.temperature.is_some() => "custom",
        Some(RoomUse::Area | RoomUse::Room) => "living_room",
        Some(RoomUse::Cooking) => "kitchen",
        Some(RoomUse::Toilet) => "toilet",
        Some(RoomUse::Bathroom) => "bathroom",
        _ if space.unheated => "storage",
        _ => "custom",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_air_layer_resists_by_its_thickness_and_the_way_heat_goes() {
        let of = |t: f64| [Way::Up, Way::Level, Way::Down].map(|way| (air_layer(t, way) * 1000.0).round() / 1000.0);
        assert_eq!((of(0.05), of(0.005), of(0.0)), ([0.16, 0.18, 0.21], [0.11; 3], [0.0; 3]));
        // between two rows, and thicker than the last
        assert_eq!((of(0.0125)[1], of(0.5)), (0.16, [0.16, 0.18, 0.23]));
    }

    #[test]
    fn what_lies_against_the_ground_loses_what_the_worked_examples_say() {
        let near = |a: f64, b: f64| (a - b).abs() < 0.002;
        // two floors of ISSO 53 (pages 59 and 65), and what is the least
        assert!(near(in_ground(true, 0.36954, 14.29, 0.0), 0.181), "{}", in_ground(true, 0.36954, 14.29, 0.0));
        assert!(near(in_ground(true, 0.31, 12.07, 0.0), 0.177), "{}", in_ground(true, 0.31, 12.07, 0.0));
        assert_eq!(in_ground(true, 0.05, 50.0, 5.0), 0.1);
        // deeper and larger is less, and a wall goes by its depth alone
        assert!(in_ground(true, 0.3, 5.0, 2.0) < in_ground(true, 0.3, 5.0, 0.0) && in_ground(false, 0.5, 5.0, 2.0) < in_ground(false, 0.5, 5.0, 0.0));
        assert_eq!(in_ground(false, 0.5, 5.0, 1.0), in_ground(false, 0.5, 40.0, 1.0));
    }

    #[test]
    fn a_layer_of_studs_lies_between_its_two_limits() {
        // 0.14 m of insulation (0.035) with 15 % timber (0.13), a board of 0.0125 m (0.25) inside
        let (timber, wool, board) = (0.14 / 0.13, 0.14 / 0.035, 0.0125 / 0.25);
        let sheets = vec![vec![(0.15, timber), (0.85, wool)], vec![(1.0, board)]];
        let upper = 1.0 / (0.15 / (timber + board + 0.17) + 0.85 / (wool + board + 0.17));
        let lower = 0.17 + board + 1.0 / (0.15 / timber + 0.85 / wool);
        let (r, apart) = combined(&sheets, 0.17);
        assert!((r - (upper + lower) / 2.0).abs() < 1e-12 && (apart - upper / lower).abs() < 1e-12 && upper > lower);
        // worked out: 3.1538 and 3.0626 (m²K/W)
        assert!((upper - 3.1538).abs() < 1e-4 && (lower - 3.0626).abs() < 1e-4, "{upper} {lower}");
        // alike all over it is the layers added up
        assert!((combined(&[vec![(1.0, 2.0)], vec![(1.0, 0.5)]], 0.17).0 - 2.67).abs() < 1e-12);
    }

    #[test]
    fn a_figure_is_read_with_its_unit_and_a_comma() {
        assert_eq!(["1.1 W/(m²K)", "0,85", " 2 ", "none", "0", ""].map(leading), [Some(1.1), Some(0.85), Some(2.0), None, None, None]);
    }

    #[test]
    fn a_way_is_named_after_the_wind_it_is_nearest_to() {
        assert_eq!([0.0, 44.0, 90.0, 181.0, 338.0, 359.0].map(compass), ["N", "NE", "E", "S", "N", "N"]);
    }
}
