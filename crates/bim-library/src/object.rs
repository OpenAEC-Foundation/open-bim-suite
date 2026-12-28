//! Object types: the things of a building that are placed as one piece: doors and windows,
//! stairs, sanitary and kitchen fittings, furniture, and the terminals and appliances of the
//! services (radiators, heat pumps, ventilation units and valves, luminaires, sockets, smoke
//! detectors, lifts, solar panels).
//!
//! An object type is of a **group** (what it is, and so its discipline, its IFC class and its
//! NL-SfB group), has a size (width, depth, height: the box it takes), the height it is
//! mounted at, what it is made of, properties of its own (a luminaire's power, a valve's air
//! flow) and its level of development ([`crate::lod`]).
//!
//! - LOD 200: a generic object of about the right size, to reserve its place ("toilet").
//! - LOD 300: a specific object: a standard size or a kind of its own ("wall-hung toilet 360 ×
//!   540", "inner door 880 × 2315").
//! - LOD 350 and 400 are for objects with their connections and their parts worked out; the
//!   library's own objects stop at LOD 300, a manufacturer's go further.
//!
//! The suite draws an object as a box of its size. A door or a window cuts an opening of its
//! width and height in the wall it stands in.
//!
//! In IFCX an object type is a node of its type class (`IfcDoorType`, `IfcLightFixtureType`,
//! ...) with its predefined type, its English name, its NL-SfB code as `nlsfb::class` and
//! `openaec::objecttype` (all of it). A library holds its object types
//! ([`crate::Library::object_types`]).

use crate::lod::Lod;
use crate::material::Names;
use crate::{uuid, Lang, LibraryError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The attribute of a type node with its object type.
pub const OBJECT_TYPE: &str = "openaec::objecttype";

/// What an object is of: architecture, or one of the services.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trade {
    Architecture,
    Interior,
    Heating,
    Ventilation,
    Plumbing,
    Electrical,
    Safety,
    Transport,
}

impl Trade {
    pub const ALL: [Trade; 8] = [Trade::Architecture, Trade::Interior, Trade::Heating, Trade::Ventilation, Trade::Plumbing, Trade::Electrical, Trade::Safety, Trade::Transport];

    /// Its name in Dutch and in English.
    pub fn name(self, lang: Lang) -> &'static str {
        let (nl, en) = match self {
            Trade::Architecture => ("bouwkundig", "architecture"),
            Trade::Interior => ("inrichting", "interior"),
            Trade::Heating => ("verwarming en koeling", "heating and cooling"),
            Trade::Ventilation => ("ventilatie", "ventilation"),
            Trade::Plumbing => ("water en afvoer", "plumbing and drainage"),
            Trade::Electrical => ("elektra en verlichting", "electrical and lighting"),
            Trade::Safety => ("brand en beveiliging", "fire and security"),
            Trade::Transport => ("transport", "transport"),
        };
        if lang == Lang::Nl {
            nl
        } else {
            en
        }
    }
}

/// What an object is: its group in the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ObjectGroup {
    Door,
    Window,
    Stair,
    Railing,
    Sanitary,
    Kitchen,
    Furniture,
    Appliance,
    /// What gives off heat or cold in a room: radiators, convectors, floor heating manifolds.
    HeatEmitter,
    /// What makes heat or cold: boilers, heat pumps, chillers, buffer tanks.
    HeatSource,
    /// Units that move and treat air: heat recovery units, fans, air handling units.
    VentilationUnit,
    /// Where air enters or leaves a room: valves, grilles, diffusers.
    AirTerminal,
    /// Taps, water heaters, pumps, meters.
    WaterFitting,
    /// Floor gullies, roof outlets, inspection chambers.
    Drain,
    /// Distribution boards, inverters, charging points.
    ElectricalEquipment,
    /// Sockets, switches, data outlets.
    Outlet,
    Luminaire,
    SolarPanel,
    /// Detectors, call points, extinguishers, hose reels, emergency lighting.
    FireSafety,
    /// Cameras, access control, intercoms.
    Security,
    Lift,
}

impl ObjectGroup {
    /// Whether a flow goes through what is of this group, and whether it can give it pressure.
    pub fn flow(self) -> (bool, bool) {
        let moves = matches!(self, Self::VentilationUnit | Self::HeatSource | Self::WaterFitting);
        (moves || matches!(self, Self::AirTerminal | Self::HeatEmitter), moves)
    }

    pub const ALL: [ObjectGroup; 21] = [
        ObjectGroup::Door,
        ObjectGroup::Window,
        ObjectGroup::Stair,
        ObjectGroup::Railing,
        ObjectGroup::Sanitary,
        ObjectGroup::Kitchen,
        ObjectGroup::Furniture,
        ObjectGroup::Appliance,
        ObjectGroup::HeatEmitter,
        ObjectGroup::HeatSource,
        ObjectGroup::VentilationUnit,
        ObjectGroup::AirTerminal,
        ObjectGroup::WaterFitting,
        ObjectGroup::Drain,
        ObjectGroup::ElectricalEquipment,
        ObjectGroup::Outlet,
        ObjectGroup::Luminaire,
        ObjectGroup::SolarPanel,
        ObjectGroup::FireSafety,
        ObjectGroup::Security,
        ObjectGroup::Lift,
    ];

    pub fn trade(self) -> Trade {
        use ObjectGroup::*;
        match self {
            Door | Window | Stair | Railing => Trade::Architecture,
            Sanitary | Kitchen | Furniture | Appliance => Trade::Interior,
            HeatEmitter | HeatSource => Trade::Heating,
            VentilationUnit | AirTerminal => Trade::Ventilation,
            WaterFitting | Drain => Trade::Plumbing,
            ElectricalEquipment | Outlet | Luminaire | SolarPanel => Trade::Electrical,
            FireSafety | Security => Trade::Safety,
            Lift => Trade::Transport,
        }
    }

    /// Its name in Dutch and in English, in the plural: what the library's tree lists.
    pub fn name(self, lang: Lang) -> &'static str {
        use ObjectGroup::*;
        let (nl, en) = match self {
            Door => ("deuren", "doors"),
            Window => ("ramen", "windows"),
            Stair => ("trappen", "stairs"),
            Railing => ("balustrades en leuningen", "railings"),
            Sanitary => ("sanitair", "sanitary fittings"),
            Kitchen => ("keukens", "kitchens"),
            Furniture => ("meubilair", "furniture"),
            Appliance => ("apparaten", "appliances"),
            HeatEmitter => ("radiatoren en afgifte", "heat emitters"),
            HeatSource => ("opwekkers", "heat and cold sources"),
            VentilationUnit => ("ventilatie-units", "ventilation units"),
            AirTerminal => ("ventielen en roosters", "air terminals"),
            WaterFitting => ("kranen en toestellen", "water fittings"),
            Drain => ("putten en afvoeren", "drains"),
            ElectricalEquipment => ("verdelers en apparatuur", "electrical equipment"),
            Outlet => ("wandcontactdozen en schakelaars", "sockets and switches"),
            Luminaire => ("verlichting", "luminaires"),
            SolarPanel => ("zonnepanelen", "solar panels"),
            FireSafety => ("brandveiligheid", "fire safety"),
            Security => ("beveiliging", "security"),
            Lift => ("liften", "lifts"),
        };
        if lang == Lang::Nl {
            nl
        } else {
            en
        }
    }

    /// The IFC class (IFC4.3) of its objects and of their type, and the predefined type an
    /// object has unless it says another.
    pub fn ifc(self) -> (&'static str, &'static str, &'static str) {
        use ObjectGroup::*;
        match self {
            Door => ("IfcDoor", "IfcDoorType", "DOOR"),
            Window => ("IfcWindow", "IfcWindowType", "WINDOW"),
            Stair => ("IfcStair", "IfcStairType", "STRAIGHT_RUN_STAIR"),
            Railing => ("IfcRailing", "IfcRailingType", "BALUSTRADE"),
            Sanitary => ("IfcSanitaryTerminal", "IfcSanitaryTerminalType", "NOTDEFINED"),
            Kitchen | Furniture => ("IfcFurniture", "IfcFurnitureType", "NOTDEFINED"),
            Appliance => ("IfcElectricAppliance", "IfcElectricApplianceType", "NOTDEFINED"),
            HeatEmitter => ("IfcSpaceHeater", "IfcSpaceHeaterType", "RADIATOR"),
            HeatSource => ("IfcBoiler", "IfcBoilerType", "NOTDEFINED"),
            VentilationUnit => ("IfcUnitaryEquipment", "IfcUnitaryEquipmentType", "AIRHANDLER"),
            AirTerminal => ("IfcAirTerminal", "IfcAirTerminalType", "DIFFUSER"),
            WaterFitting => ("IfcValve", "IfcValveType", "FAUCET"),
            Drain => ("IfcWasteTerminal", "IfcWasteTerminalType", "FLOORWASTE"),
            ElectricalEquipment => ("IfcElectricDistributionBoard", "IfcElectricDistributionBoardType", "DISTRIBUTIONBOARD"),
            Outlet => ("IfcOutlet", "IfcOutletType", "POWEROUTLET"),
            Luminaire => ("IfcLightFixture", "IfcLightFixtureType", "POINTSOURCE"),
            SolarPanel => ("IfcSolarDevice", "IfcSolarDeviceType", "SOLARPANEL"),
            FireSafety => ("IfcSensor", "IfcSensorType", "SMOKESENSOR"),
            Security => ("IfcAudioVisualAppliance", "IfcAudioVisualApplianceType", "CAMERA"),
            Lift => ("IfcTransportElement", "IfcTransportElementType", "ELEVATOR"),
        }
    }

    /// The NL-SfB group its objects are of unless they say another code.
    pub fn code(self) -> &'static str {
        use ObjectGroup::*;
        match self {
            Door => "32",
            Window => "31",
            Stair => "24",
            Railing => "34",
            Sanitary => "74",
            Kitchen => "73",
            Furniture => "82",
            Appliance => "83",
            HeatEmitter => "56",
            HeatSource => "51",
            VentilationUnit | AirTerminal => "57",
            WaterFitting => "53",
            Drain => "52",
            ElectricalEquipment => "61",
            Outlet => "62",
            Luminaire => "63",
            SolarPanel => "61",
            FireSafety | Security => "65",
            Lift => "66",
        }
    }

    /// Whether its objects cut an opening in the wall they stand in.
    pub fn opening(self) -> bool {
        matches!(self, ObjectGroup::Door | ObjectGroup::Window)
    }
}

/// A side of the box an object takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Left,
    Right,
    Front,
    Back,
    Top,
    Bottom,
}

impl Side {
    pub const ALL: [Side; 6] = [Side::Left, Side::Right, Side::Front, Side::Back, Side::Top, Side::Bottom];

    /// Its name in Dutch and in English.
    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            Side::Left => ("links", "left"),
            Side::Right => ("rechts", "right"),
            Side::Front => ("voor", "front"),
            Side::Back => ("achter", "back"),
            Side::Top => ("boven", "top"),
            Side::Bottom => ("onder", "bottom"),
        }
    }

    /// How far a place on it may lie each way (see [`TypeConnector::at`]) on a box of `size`.
    fn reach(self, [width, depth, height]: [f64; 3]) -> [(f64, f64); 2] {
        let (across, along, up) = ((-width / 2.0, width / 2.0), (-depth / 2.0, depth / 2.0), (0.0, height));
        match self {
            Side::Left | Side::Right => [along, up],
            Side::Front | Side::Back => [across, up],
            Side::Top | Side::Bottom => [across, along],
        }
    }
}

/// Where a run of a building service connects to the objects of a type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypeConnector {
    pub side: Side,
    /// Its place on that side, in metres. On an upright side: from the middle of the side (to the
    /// right on the front and the back, to the back on the left and the right), and above the
    /// underside. On the top and the bottom: from the middle, to the right and to the back.
    pub at: [f64; 2],
    /// The kind of run it takes: a duct, a pipe or a cable tray.
    pub role: crate::LinearRole,
    /// The service it is of, by its key ("heating_supply"); with none that of the object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    /// Its diameter, in metres.
    pub size: f64,
}

impl TypeConnector {
    /// The kinds of run a connector can take.
    pub const ROLES: [crate::LinearRole; 3] = [crate::LinearRole::Duct, crate::LinearRole::Pipe, crate::LinearRole::CableTray];

    /// Where it is on an object of `size`, from the middle of the object's underside (to the
    /// right, to the back, up), and the way a run leaves it.
    pub fn placed(&self, size: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        let ([width, depth, height], [a, b]) = (size, self.at);
        match self.side {
            Side::Left => ([-width / 2.0, a, b], [-1.0, 0.0, 0.0]),
            Side::Right => ([width / 2.0, a, b], [1.0, 0.0, 0.0]),
            Side::Front => ([a, -depth / 2.0, b], [0.0, -1.0, 0.0]),
            Side::Back => ([a, depth / 2.0, b], [0.0, 1.0, 0.0]),
            Side::Top => ([a, b, height], [0.0, 0.0, 1.0]),
            Side::Bottom => ([a, b, 0.0], [0.0, 0.0, -1.0]),
        }
    }

    /// The same connector on another side of an object of `size`, as near to its place as that
    /// side allows.
    pub fn on(&self, side: Side, size: [f64; 3]) -> Self {
        let [a, b] = side.reach(size);
        Self { side, at: [self.at[0].clamp(a.0, a.1), self.at[1].clamp(b.0, b.1)], ..self.clone() }
    }

    fn holds(&self, size: [f64; 3]) -> bool {
        let within = |v: f64, (lo, hi): (f64, f64)| v.is_finite() && v > lo - 1e-9 && v < hi + 1e-9;
        let [a, b] = self.side.reach(size);
        within(self.at[0], a) && within(self.at[1], b)
    }
}

/// A side an elevation or a section sees an object from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    Front,
    Back,
    /// Either side: its component is drawn as the right side is seen, with the front at the left.
    Side,
}

/// The 2D component an object is drawn by from one side, and the one in place of it at a level of
/// detail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceComponent {
    pub every: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub at: std::collections::BTreeMap<crate::detail::Detail, String>,
}

/// The one of `detail` where there is one with a drawing, else the one of every level.
fn of_level<'a>(every: &'a str, at: &'a std::collections::BTreeMap<crate::detail::Detail, String>, detail: crate::detail::Detail) -> &'a str {
    at.get(&detail).map(String::as_str).filter(|id| crate::component::drawing(id).is_some()).unwrap_or(every)
}

/// An object type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectType {
    /// Stable and never shown: what elements refer to.
    pub id: String,
    pub group: ObjectGroup,
    pub names: Names,
    /// Its width, its depth and its height, in metres: the box it takes.
    pub size: [f64; 3],
    /// How high above the floor its underside is mounted, in metres.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub base: f64,
    pub lod: Lod,
    /// The IFC predefined type, where it is not its group's ("WASHHANDBASIN").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predefined: Option<String>,
    /// The IFC class of its objects and of its type, where it is not its group's (a heat pump
    /// among the heat sources: "IfcHeatPump").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// The key of the material it is of, where the library has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// An NL-SfB code of its own, in place of its group's ("31.2").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Properties of its own, by their name and with their unit ("Power", "40 W").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<(String, String)>,
    /// What a delivery asks of it beside its code ([`crate::ils`]): whether it is external and
    /// its fire rating; what is none follows from its code.
    #[serde(default, skip_serializing_if = "crate::ils::Delivery::is_empty")]
    pub delivery: crate::ils::Delivery,
    /// Where the runs of the building services connect to it. None of its own: as is usual for
    /// what it is placed as (a radiator, a boiler).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connectors: Vec<TypeConnector>,
    /// The most that may go through it (cubic metres an hour) and the most pressure it gives
    /// (pascals), as its maker says: what a network asks of it is held to them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_flow: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_pressure: Option<f64>,
    /// The 2D component ([`crate::component`]) a floor plan draws its objects by, in place of
    /// their geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_component: Option<String>,
    /// The component drawn in place of that one where a plan shows this level of detail.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub plan_at: std::collections::BTreeMap<crate::detail::Detail, String>,
    /// The components an elevation and an upright section draw its objects by, seen straight from
    /// a side. A side without one is drawn by its shape.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub faces: std::collections::BTreeMap<Face, FaceComponent>,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

impl ObjectType {
    /// An object of `group` at LOD 200: generic, of about `size`.
    pub fn new(id: &str, group: ObjectGroup, names: Names, size: [f64; 3]) -> Self {
        Self { id: id.into(), group, names, size, base: 0.0, lod: Lod::L200, predefined: None, class: None, material: None, code: None, properties: Vec::new(), delivery: Default::default(), connectors: Vec::new(), most_flow: None, most_pressure: None, plan_component: None, plan_at: Default::default(), faces: Default::default() }
    }

    pub fn name(&self, lang: Lang) -> &str {
        self.names.get(lang)
    }

    /// The component a floor plan that shows `detail` draws its objects by: the one of that level
    /// where there is one with a drawing, else the one of every level. None where it has none.
    pub fn plan_component_at(&self, detail: crate::detail::Detail) -> Option<&str> {
        Some(of_level(self.plan_component.as_deref()?, &self.plan_at, detail))
    }

    /// The component an elevation that shows `detail` draws its objects by from side `face`. None
    /// where it has none with a drawing.
    pub fn face_component_at(&self, face: Face, detail: crate::detail::Detail) -> Option<&str> {
        let own = self.faces.get(&face)?;
        Some(of_level(&own.every, &own.at, detail)).filter(|id| crate::component::drawing(id).is_some())
    }

    /// What is set as its component on a floor plan (no `face`) or from a side: that of every
    /// level, or that of `level` alone.
    pub fn component_set(&self, face: Option<Face>, level: Option<crate::detail::Detail>) -> Option<&str> {
        let (every, at) = match face {
            None => (self.plan_component.as_ref(), Some(&self.plan_at)),
            Some(face) => (self.faces.get(&face).map(|f| &f.every), self.faces.get(&face).map(|f| &f.at)),
        };
        match level {
            None => every,
            Some(level) => at?.get(&level),
        }
        .map(String::as_str)
    }

    /// Sets that component, or takes it away. Without one for every level there is none for one
    /// of them.
    pub fn set_component(&mut self, face: Option<Face>, level: Option<crate::detail::Detail>, component: Option<String>) {
        match (level, component) {
            (None, component) => match (face, component) {
                (None, component) => {
                    if component.is_none() {
                        self.plan_at.clear();
                    }
                    self.plan_component = component;
                }
                (Some(face), None) => drop(self.faces.remove(&face)),
                (Some(face), Some(every)) => {
                    let at = self.faces.remove(&face).map(|f| f.at).unwrap_or_default();
                    self.faces.insert(face, FaceComponent { every, at });
                }
            },
            (Some(level), component) => {
                let at = match face {
                    None => Some(&mut self.plan_at).filter(|_| self.plan_component.is_some()),
                    Some(face) => self.faces.get_mut(&face).map(|f| &mut f.at),
                };
                let Some(at) = at else { return };
                match component {
                    Some(component) => drop(at.insert(level, component)),
                    None => drop(at.remove(&level)),
                }
            }
        }
    }

    /// The IFC class of its objects, the class of its type and its predefined type.
    pub fn ifc(&self) -> (String, String, String) {
        let (class, type_class, predefined) = self.group.ifc();
        let (class, type_class) = match &self.class {
            Some(own) => (own.clone(), format!("{own}Type")),
            None => (class.to_string(), type_class.to_string()),
        };
        (class, type_class, self.predefined.clone().unwrap_or_else(|| predefined.to_string()))
    }

    /// Its NL-SfB code: its own, else its group's.
    pub fn nlsfb(&self) -> String {
        self.code.clone().unwrap_or_else(|| self.group.code().to_string())
    }

    /// Whether it holds together: an id, a name in every language, a box of positive sizes no
    /// larger than a building part (50 m), a mounting height that is a number, a code that is
    /// one, an IFC class that is one, connectors for the services on its sides.
    pub fn check(&self) -> Result<(), LibraryError> {
        if self.id.trim().is_empty() {
            return Err(LibraryError::NoKey);
        }
        let bad = |what: &str| Err(LibraryError::BadObject(format!("{}: {what}", self.id)));
        if Lang::ALL.into_iter().any(|lang| self.name(lang).trim().is_empty()) {
            return bad("a name in every language");
        }
        if self.size.iter().any(|v| !v.is_finite() || *v < crate::MIN_THICKNESS || *v > 50.0) {
            return bad("a width, a depth and a height between 0.1 mm and 50 m");
        }
        if !self.base.is_finite() || self.base.abs() > 500.0 {
            return bad("a mounting height");
        }
        if let Some(code) = &self.code {
            if !crate::nlsfb::valid(code) {
                return Err(LibraryError::BadCode(code.clone()));
            }
        }
        if self.class.as_ref().is_some_and(|class| !class.starts_with("Ifc") || class.len() < 5 || !class.chars().all(|c| c.is_ascii_alphanumeric())) {
            return bad("an IFC class");
        }
        if self.connectors.iter().any(|c| !TypeConnector::ROLES.contains(&c.role)) {
            return bad("connectors for ducts, pipes or cable trays");
        }
        if self.connectors.iter().any(|c| !c.holds(self.size)) {
            return bad("its connectors on its sides");
        }
        if self.connectors.iter().any(|c| !(c.size.is_finite() && c.size > 0.0)) {
            return bad("connectors of a diameter above zero");
        }
        if [self.most_flow, self.most_pressure].into_iter().flatten().any(|v| !(v.is_finite() && v > 0.0)) {
            return bad("a highest flow and pressure above zero");
        }
        Ok(())
    }
}

/// The path of the node of object type `id`.
pub fn path(id: &str) -> String {
    uuid(&format!("openaec-library/objecttype/{id}"))
}

/// The node of an object type.
pub fn node(object: &ObjectType) -> Value {
    let (_, type_class, predefined) = object.ifc();
    let mut node = json!({
        "path": path(&object.id),
        "attributes": {
            "bsi::ifc::class": crate::schema::class_value(&type_class),
            "bsi::ifc::prop::Name": object.name(Lang::En),
            "bsi::ifc::prop::PredefinedType": predefined,
            crate::nlsfb::CLASS: crate::nlsfb::class_value(&object.nlsfb()),
            OBJECT_TYPE: object,
        }
    });
    // what a delivery asks of it, as IFC's own properties (`Pset_DoorCommon` and its likes)
    if let Some(attributes) = node["attributes"].as_object_mut() {
        for (name, value) in object.delivery_properties() {
            attributes.insert(format!("bsi::ifc::prop::{name}"), value);
        }
        // the size of what fills an opening, over its frame, in metres
        if matches!(object.group, ObjectGroup::Door | ObjectGroup::Window) {
            let [width, _, height] = object.size;
            attributes.insert("bsi::ifc::prop::Width".into(), width.into());
            attributes.insert("bsi::ifc::prop::Height".into(), height.into());
        }
    }
    node
}

/// The object types a library starts with, at LOD 200, to reserve a place with: a generic object
/// of each group, and one of each kind of appliance a duct, a pipe or a cable goes to, with its
/// connectors. The catalogues of specific objects are library files of their own.
pub fn starter() -> Vec<ObjectType> {
    use ObjectGroup::*;
    use Side::*;
    let of = |group: ObjectGroup, key: &str, nl: &str, en: &str, de: &str, fr: &str, size: [f64; 3], base: f64| ObjectType { base, ..ObjectType::new(&format!("object.{key}"), group, Names::new(nl, en, de, fr), size) };
    // where runs connect: the side, the place on it, the service (none: that of the object) and the diameter
    let pipe = |side: Side, at: [f64; 2], service: Option<&str>, size: f64| TypeConnector { side, at, role: crate::LinearRole::Pipe, service: service.map(String::from), size };
    let duct = |side: Side, at: [f64; 2], service: Option<&str>, size: f64| TypeConnector { role: crate::LinearRole::Duct, ..pipe(side, at, service, size) };
    let cable = |side: Side, at: [f64; 2], service: Option<&str>| TypeConnector { role: crate::LinearRole::CableTray, ..pipe(side, at, service, 0.02) };
    // what stands in a run: it goes on at both ends, half way up
    let in_run = |run: &dyn Fn(Side, [f64; 2], Option<&str>, f64) -> TypeConnector, height: f64, size: f64| vec![run(Left, [0.0, height / 2.0], None, size), run(Right, [0.0, height / 2.0], None, size)];
    let with = |object: ObjectType, connectors: Vec<TypeConnector>| ObjectType { connectors, ..object };
    // one of another IFC class than its group, or that says what kind it is of its class
    let kind = |object: ObjectType, class: &str, predefined: &str| ObjectType { class: (object.group.ifc().0 != class).then(|| class.to_string()), predefined: Some(predefined.into()), ..object };
    // drawn by signs of the suite's own: on a floor plan, and from the front and the side
    let drawn = |object: ObjectType, sign: &str| {
        let of = |view: &str| FaceComponent { every: format!("{sign}{view}"), at: Default::default() };
        let faces = [(Face::Front, of(crate::signs::FRONT)), (Face::Side, of(crate::signs::SIDE))].into_iter().collect();
        ObjectType { plan_component: Some(sign.into()), faces, ..object }
    };
    // the first of a group is the generic one of that group
    vec![
        of(Door, "door", "deur", "door", "Tür", "porte", [0.93, 0.1, 2.315], 0.0),
        of(Window, "window", "raam", "window", "Fenster", "fenêtre", [1.2, 0.1, 1.5], 0.9),
        of(Stair, "stair", "trap", "stair", "Treppe", "escalier", [1.0, 3.6, 2.8], 0.0),
        of(Railing, "railing", "balustrade", "railing", "Geländer", "garde-corps", [2.0, 0.05, 1.0], 0.0),
        with(drawn(of(Sanitary, "toilet", "toilet", "toilet", "WC", "WC", [0.4, 0.55, 0.4], 0.0), crate::signs::TOILET), vec![pipe(Back, [-0.12, 0.32], Some("cold_water"), 0.015), pipe(Back, [0.0, 0.18], Some("waste"), 0.09)]),
        with(
            drawn(kind(of(Sanitary, "basin", "wastafel", "basin", "Waschbecken", "lavabo", [0.6, 0.45, 0.2], 0.7), "IfcSanitaryTerminal", "WASHHANDBASIN"), crate::signs::BASIN),
            vec![pipe(Back, [0.08, 0.14], Some("cold_water"), 0.015), pipe(Back, [-0.08, 0.14], Some("hot_water"), 0.015), pipe(Back, [0.0, 0.05], Some("waste"), 0.04)],
        ),
        with(
            drawn(kind(of(Sanitary, "shower", "douche", "shower", "Dusche", "douche", [0.9, 0.9, 2.1], 0.0), "IfcSanitaryTerminal", "SHOWER"), crate::signs::SHOWER),
            vec![pipe(Back, [0.075, 1.1], Some("cold_water"), 0.015), pipe(Back, [-0.075, 1.1], Some("hot_water"), 0.015), pipe(Bottom, [0.0, 0.0], Some("waste"), 0.05)],
        ),
        of(Kitchen, "kitchen-unit", "keukenkast", "kitchen unit", "Küchenschrank", "meuble de cuisine", [0.6, 0.6, 0.9], 0.0),
        of(Furniture, "table", "tafel", "table", "Tisch", "table", [1.6, 0.9, 0.75], 0.0),
        of(Appliance, "appliance", "apparaat", "appliance", "Gerät", "appareil", [0.6, 0.6, 0.85], 0.0),
        with(of(HeatEmitter, "radiator", "radiator", "radiator", "Heizkörper", "radiateur", [1.0, 0.1, 0.6], 0.15), vec![pipe(Left, [0.0, 0.06], Some("heating_supply"), 0.015), pipe(Right, [0.0, 0.06], Some("heating_return"), 0.015)]),
        // (without connectors: a boiler has gas and a flue, a heat pump neither, and each has its own)
        of(HeatSource, "heat-source", "opwekker", "heat source", "Wärmeerzeuger", "générateur de chaleur", [0.6, 0.6, 1.8], 0.0),
        with(kind(of(HeatSource, "pump", "pomp", "pump", "Pumpe", "pompe", [0.18, 0.15, 0.18], 1.0), "IfcPump", "CIRCULATOR"), in_run(&pipe, 0.18, 0.028)),
        with(
            kind(of(HeatSource, "water-tank", "boilervat", "water tank", "Warmwasserspeicher", "ballon d'eau chaude", [0.6, 0.6, 1.5], 0.0), "IfcTank", "STORAGE"),
            vec![pipe(Right, [0.0, 0.15], Some("cold_water"), 0.022), pipe(Top, [0.0, 0.0], Some("hot_water"), 0.022)],
        ),
        with(
            of(VentilationUnit, "ventilation-unit", "ventilatie-unit", "ventilation unit", "Lüftungsgerät", "centrale de ventilation", [0.75, 0.55, 0.85], 0.0),
            vec![duct(Top, [-0.2, 0.0], Some("return_air"), 0.16), duct(Top, [0.0, 0.0], Some("exhaust_air"), 0.16), duct(Top, [0.2, 0.0], Some("supply_air"), 0.16)],
        ),
        with(kind(of(VentilationUnit, "fan", "ventilator", "fan", "Ventilator", "ventilateur", [0.6, 0.6, 0.3], 2.5), "IfcFan", "CENTRIFUGALRADIAL"), in_run(&duct, 0.3, 0.25)),
        with(kind(of(VentilationUnit, "silencer", "geluiddemper", "silencer", "Schalldämpfer", "silencieux", [0.9, 0.35, 0.35], 2.5), "IfcDuctSilencer", "ROUND"), in_run(&duct, 0.35, 0.25)),
        with(kind(of(VentilationUnit, "damper", "regelklep", "damper", "Drosselklappe", "registre", [0.2, 0.25, 0.25], 2.5), "IfcDamper", "BALANCINGDAMPER"), in_run(&duct, 0.25, 0.2)),
        with(kind(of(VentilationUnit, "fire-damper", "brandklep", "fire damper", "Brandschutzklappe", "clapet coupe-feu", [0.3, 0.3, 0.3], 2.5), "IfcDamper", "FIREDAMPER"), in_run(&duct, 0.3, 0.2)),
        with(of(AirTerminal, "air-terminal", "ventiel", "air terminal", "Luftdurchlass", "bouche d'air", [0.15, 0.15, 0.05], 2.55), vec![duct(Top, [0.0, 0.0], None, 0.125)]),
        with(of(WaterFitting, "tap", "kraan", "tap", "Armatur", "robinet", [0.15, 0.2, 0.2], 0.9), vec![pipe(Back, [0.05, 0.1], Some("cold_water"), 0.015), pipe(Back, [-0.05, 0.1], Some("hot_water"), 0.015)]),
        with(kind(of(WaterFitting, "stop-valve", "afsluiter", "stop valve", "Absperrventil", "vanne d'arrêt", [0.1, 0.1, 0.15], 1.0), "IfcValve", "ISOLATING"), in_run(&pipe, 0.15, 0.022)),
        with(kind(of(WaterFitting, "water-meter", "watermeter", "water meter", "Wasserzähler", "compteur d'eau", [0.15, 0.1, 0.12], 1.0), "IfcFlowMeter", "WATERMETER"), in_run(&pipe, 0.12, 0.022)),
        with(of(Drain, "floor-gully", "vloerput", "floor gully", "Bodenablauf", "siphon de sol", [0.15, 0.15, 0.1], 0.0), vec![pipe(Bottom, [0.0, 0.0], Some("waste"), 0.05)]),
        with(of(ElectricalEquipment, "distribution-board", "groepenkast", "distribution board", "Verteiler", "tableau électrique", [0.4, 0.15, 0.6], 1.2), vec![cable(Top, [0.0, 0.0], Some("power"))]),
        with(of(Outlet, "socket", "wandcontactdoos", "socket", "Steckdose", "prise", [0.08, 0.04, 0.08], 0.3), vec![cable(Back, [0.0, 0.04], None)]),
        with(kind(of(Outlet, "switch", "schakelaar", "switch", "Schalter", "interrupteur", [0.08, 0.04, 0.08], 1.05), "IfcSwitchingDevice", "TOGGLESWITCH"), vec![cable(Back, [0.0, 0.04], Some("power"))]),
        with(kind(of(ElectricalEquipment, "thermostat", "thermostaat", "thermostat", "Thermostat", "thermostat", [0.08, 0.03, 0.08], 1.5), "IfcUnitaryControlElement", "THERMOSTAT"), vec![cable(Back, [0.0, 0.04], Some("data"))]),
        with(kind(of(ElectricalEquipment, "co2-sensor", "CO2-sensor", "CO2 sensor", "CO2-Sensor", "capteur de CO2", [0.08, 0.03, 0.08], 1.5), "IfcSensor", "CO2SENSOR"), vec![cable(Back, [0.0, 0.04], Some("data"))]),
        with(kind(of(ElectricalEquipment, "controller", "regelaar", "controller", "Regler", "régulateur", [0.3, 0.12, 0.4], 1.3), "IfcController", "PROGRAMMABLE"), vec![cable(Top, [-0.075, 0.0], Some("power")), cable(Top, [0.075, 0.0], Some("data"))]),
        with(of(Luminaire, "luminaire", "armatuur", "luminaire", "Leuchte", "luminaire", [0.6, 0.6, 0.08], 2.52), vec![cable(Top, [0.0, 0.0], Some("power"))]),
        of(SolarPanel, "solar-panel", "zonnepaneel", "solar panel", "Solarmodul", "panneau solaire", [1.1, 1.75, 0.035], 0.0),
        of(FireSafety, "smoke-detector", "rookmelder", "smoke detector", "Rauchmelder", "détecteur de fumée", [0.1, 0.1, 0.05], 2.55),
        with(kind(of(FireSafety, "sprinkler", "sprinkler", "sprinkler", "Sprinkler", "sprinkler", [0.06, 0.06, 0.06], 2.54), "IfcFireSuppressionTerminal", "SPRINKLER"), vec![pipe(Top, [0.0, 0.0], Some("fire_water"), 0.025)]),
        of(Security, "camera", "camera", "camera", "Kamera", "caméra", [0.1, 0.15, 0.1], 2.4),
        of(Lift, "lift", "lift", "lift", "Aufzug", "ascenseur", [1.6, 1.8, 2.3], 0.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_group_has_a_trade_a_class_a_code_and_a_generic_object() {
        let objects = starter();
        let ids: HashSet<&str> = objects.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(ids.len(), objects.len());
        for group in ObjectGroup::ALL {
            let (class, type_class, predefined) = group.ifc();
            assert!(class.starts_with("Ifc") && type_class == format!("{class}Type") && !predefined.is_empty(), "{group:?}");
            assert!(crate::nlsfb::valid(group.code()) && !group.name(Lang::Nl).is_empty() && !group.name(Lang::De).is_empty(), "{group:?}");
            // the first one is the generic one: it says no class of its own
            let generic = objects.iter().find(|o| o.group == group).unwrap_or_else(|| panic!("{group:?}"));
            assert!(generic.class.is_none(), "{}", generic.id);
        }
        for object in &objects {
            object.check().unwrap_or_else(|e| panic!("{}: {e}", object.id));
            assert_eq!(object.lod, Lod::L200, "{}", object.id);
        }
        // every trade has groups; doors and windows cut openings
        for trade in Trade::ALL {
            assert!(ObjectGroup::ALL.iter().any(|g| g.trade() == trade), "{trade:?}");
        }
        assert_eq!(ObjectGroup::ALL.iter().filter(|g| g.opening()).count(), 2);
        assert_eq!((ObjectGroup::Luminaire.trade(), ObjectGroup::AirTerminal.trade(), ObjectGroup::Luminaire.name(Lang::Nl)), (Trade::Electrical, Trade::Ventilation, "verlichting"));
    }

    #[test]
    fn an_object_says_its_own_class_code_and_properties() {
        let mut pump = ObjectType::new("nl.heat-pump-air-water", ObjectGroup::HeatSource, Names::new("lucht-waterwarmtepomp", "air-to-water heat pump", "Luft-Wasser-Wärmepumpe", "pompe à chaleur air-eau"), [1.1, 0.45, 0.9]);
        assert_eq!(pump.ifc(), ("IfcBoiler".to_string(), "IfcBoilerType".to_string(), "NOTDEFINED".to_string()));
        pump.class = Some("IfcHeatPump".into());
        pump.lod = Lod::L300;
        pump.code = Some("51.5".into());
        pump.properties = vec![("Power".into(), "6 kW".into())];
        pump.check().unwrap();
        assert_eq!((pump.ifc(), pump.nlsfb().as_str()), (("IfcHeatPump".to_string(), "IfcHeatPumpType".to_string(), "NOTDEFINED".to_string()), "51.5"));
        let written = node(&pump);
        assert_eq!((written["attributes"]["bsi::ifc::class"]["code"].as_str(), written["attributes"]["nlsfb::class"]["code"].as_str(), written["attributes"][OBJECT_TYPE]["lod"].as_str()), (Some("IfcHeatPumpType"), Some("51.5"), Some("300")));
        assert_eq!(serde_json::from_value::<ObjectType>(written["attributes"][OBJECT_TYPE].clone()).unwrap(), pump);
        // what is left open is not written
        let generic = &starter()[0];
        let own = node(generic)["attributes"][OBJECT_TYPE].clone();
        assert!(own.get("class").is_none() && own.get("code").is_none() && own.get("properties").is_none() && own.get("base").is_none());
    }

    #[test]
    fn a_connector_lies_on_a_side_of_the_object() {
        let mut unit = ObjectType::new("unit", ObjectGroup::HeatEmitter, Names::new("unit", "unit", "unit", "unit"), [1.0, 0.2, 0.6]);
        assert!(node(&unit)["attributes"][OBJECT_TYPE].get("connectors").is_none(), "written only where it has them");
        let c = TypeConnector { side: Side::Right, at: [0.05, 0.4], role: crate::LinearRole::Pipe, service: Some("heating_supply".into()), size: 0.015 };
        assert_eq!(c.placed(unit.size), ([0.5, 0.05, 0.4], [1.0, 0.0, 0.0]));
        // on the top the second one is a depth, and there is less of it
        let top = c.on(Side::Top, unit.size);
        assert_eq!((top.at, top.placed(unit.size)), ([0.05, 0.1], ([0.05, 0.1, 0.6], [0.0, 0.0, 1.0])));
        unit.connectors = vec![c.clone(), top];
        unit.check().unwrap();
        assert_eq!(serde_json::from_value::<ObjectType>(node(&unit)["attributes"][OBJECT_TYPE].clone()).unwrap(), unit);
        let refused = |c: TypeConnector| ObjectType { connectors: vec![c], ..unit.clone() }.check().is_err();
        assert!(refused(TypeConnector { at: [0.05, 0.7], ..c.clone() }), "above the object");
        assert!(refused(TypeConnector { size: 0.0, ..c.clone() }));
        assert!(refused(TypeConnector { role: crate::LinearRole::Beam, ..c }));
    }

    #[test]
    fn what_does_not_hold_together_is_refused() {
        let ok = starter().remove(0);
        let refused = |change: &dyn Fn(&mut ObjectType)| {
            let mut object = ok.clone();
            change(&mut object);
            object.check().is_err()
        };
        assert!(refused(&|o| o.id.clear()));
        assert!(refused(&|o| o.names.fr.clear()));
        assert!(refused(&|o| o.size[1] = 0.0) && refused(&|o| o.size[2] = 80.0) && refused(&|o| o.size[0] = f64::NAN));
        assert!(refused(&|o| o.code = Some("deur".into())));
        assert!(refused(&|o| o.class = Some("Door".into())) && refused(&|o| o.class = Some("Ifc Door".into())));
        assert!(refused(&|o| o.base = f64::INFINITY));
    }
}
