use crate::app::kinds::modeller::base::ModelTool;
use bim_core::ElementId;
use openaec_ui::Language;
use std::collections::HashMap;

/// What the strip sends.
#[derive(Debug, Clone, PartialEq)]
pub enum PlaceMessage {
    /// The type picked (`None`: generic).
    Kind(Option<String>),
    /// The size picked of the service type in use, by its nominal name ("DN 25", "300x200").
    Size(String),
    /// The material picked for a wall, a floor or a roof (`None`: of no material): its type is
    /// the one of that material alone, as thick as the strip says.
    Material(Option<String>),
    Field(PlaceField, String),
    /// Enter: the fields show the values in use.
    Done,
    Location(LocationLine),
    /// What of a run lies at the height typed.
    LevelOn(LevelOn),
    /// A column's or beam's strength class (`None`: not given).
    Grade(Option<String>),
    /// The kind the linear tool places, picked in the right pane (a duct with its section): the
    /// tool stays on.
    Linear(bim_core::LinearKind, bool),
    /// What the Slab tool makes; its type goes, as types are per role.
    Role(bim_core::SlabRole),
    /// The service a run is drawn in (`None`: not given).
    Service(Option<bim_core::Service>),
    /// What the Appliance tool places; its fields take that one's usual size.
    Appliance(bim_core::PointRole),
    /// What the Cast-in tool places; its fields take that one's usual size.
    CastIn(bim_core::CastInKind),
    /// The Door tool hangs its doors the other way, or as usual.
    Mirrored(bool),
    /// The Opening tool makes round openings, or rectangles.
    Round(bool),
    /// The Stair tool gives its stairs a railing, or none.
    Railing(bool),
    /// The Stair tool draws a spiral stair round the first click, or a straight one; and it has
    /// winders where its line turns, or a landing.
    Spiral(bool),
    Winders(bool),
    Chain(bool),
    /// The Wall tool draws a rectangle, or single walls.
    Rectangle(bool),
}

/// The settings of every tool, the chain, and a value being typed.
#[derive(Debug, Clone)]
pub struct Placement {
    pub studio: Option<Box<bim_core::studio::StudioDesign>>,
    settings: HashMap<ModelTool, Settings>,
    pub chain: bool,
    /// The Wall tool draws a rectangle of four walls with two clicks.
    pub rectangle: bool,
    pub typing: Option<(PlaceField, String)>,
    /// The wall or the run of a service placed last while chaining: the next one on a face or on
    /// its side meets it where their axes cross.
    pub last_wall: Option<ElementId>,
    /// How far the runs of the chain lie over the height of the strip (metres): what an eccentric
    /// reducer took them up or down, so that the next run goes on where the last one is.
    pub flush: f64,
    /// What the Frame button starts: the Door or the Window tool, whichever was used last.
    pub frame: ModelTool,
}

impl Default for Placement {
    fn default() -> Self {
        Self { studio: None, settings: HashMap::new(), chain: true, rectangle: false, typing: None, last_wall: None, flush: 0.0, frame: ModelTool::Window }
    }
}

impl Placement {
    /// What `tool`'s next element gets.
    pub fn of(&self, tool: ModelTool) -> Settings {
        self.settings.get(&tool).cloned().unwrap_or_else(|| Settings::default_for(tool))
    }

    /// Puts `settings` in the place of `tool`'s.
    pub fn set_tool(&mut self, tool: ModelTool, settings: Settings) {
        self.set(tool, settings);
    }

    pub fn set(&mut self, tool: ModelTool, settings: Settings) {
        self.settings.insert(tool, settings);
    }

    /// A run of a service was placed and its end lies `rise` above its start (a rise typed, or a
    /// pipe's fall): the next one starts at the height it ended at. One that went straight up or down (`vertical`) was a riser, so the next runs level.
    pub fn risen(&mut self, tool: ModelTool, vertical: bool, rise: f64) {
        let mut s = self.of(tool);
        if tool.service().is_none() || rise == 0.0 {
            return;
        }
        s.height = Some(s.height.unwrap_or(crate::app::kinds::modeller::base::SERVICE_HEIGHT) + rise);
        if vertical {
            s.offset = 0.0;
        }
        self.typing = None;
        self.set(tool, s);
    }
}

/// A value of the strip typed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaceField {
    Width,
    Depth,
    Height,
    Offset,
    Sill,
    /// The neck of a hammerhead recess: its width, and its length up to the head.
    NeckWidth,
    NeckLength,
}

/// Where a wall or a beam stands on the line drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LocationLine {
    /// Its axis on the line.
    #[default]
    Centre,
    /// Its exterior face (on its right) on the line; a beam's right side.
    Exterior,
    /// Its interior face (on its left) on the line; a beam's left side.
    Interior,
}

impl LocationLine {
    pub const ALL: [LocationLine; 3] = [LocationLine::Centre, LocationLine::Exterior, LocationLine::Interior];

    /// Its name for `tool`: a wall has an exterior and an interior face, a beam a left and a
    /// right side.
    pub fn label(self, tool: ModelTool, l: Language) -> &'static str {
        match (self, tool.linear_kind().is_some()) {
            (LocationLine::Centre, _) => l.text("Hartlijn", "Centre line"),
            (LocationLine::Exterior, false) => l.text("Buitenzijde", "Exterior face"),
            (LocationLine::Interior, false) => l.text("Binnenzijde", "Interior face"),
            (LocationLine::Exterior, true) => l.text("Rechterzijde", "Right side"),
            (LocationLine::Interior, true) => l.text("Linkerzijde", "Left side"),
        }
    }

    /// How far the axis lies to the left of the line drawn, for a wall or a beam `thickness`
    /// thick.
    pub fn shift(self, thickness: f64) -> f64 {
        match self {
            LocationLine::Centre => 0.0,
            LocationLine::Exterior => thickness / 2.0,
            LocationLine::Interior => -thickness / 2.0,
        }
    }
}

/// What of a run of a building service lies at the height typed for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LevelOn {
    #[default]
    Centre,
    Top,
    Bottom,
}

impl LevelOn {
    pub const ALL: [LevelOn; 3] = [LevelOn::Centre, LevelOn::Top, LevelOn::Bottom];

    pub fn label(self, l: Language) -> &'static str {
        match self {
            LevelOn::Centre => l.text("Hart", "Centre"),
            LevelOn::Top => l.text("Bovenkant", "Top"),
            LevelOn::Bottom => l.text("Onderkant", "Bottom"),
        }
    }

    /// How far it lies above the axis of a run of `profile`.
    pub fn above_axis(self, profile: &bim_core::ProfileDef) -> f64 {
        let up = match self {
            LevelOn::Centre => return 0.0,
            LevelOn::Top => glam::DVec2::Y,
            LevelOn::Bottom => glam::DVec2::NEG_Y,
        };
        profile.profile().map_or(0.0, |p| up.y * p.support(up))
    }
}

/// The name of a service in the interface language.
pub fn service_label(service: bim_core::Service, l: Language) -> &'static str {
    use bim_core::Service as S;
    match service {
        S::SupplyAir => l.text("Toevoerlucht", "Supply air"),
        S::ReturnAir => l.text("Retourlucht", "Return air"),
        S::ExhaustAir => l.text("Afvoerlucht", "Exhaust air"),
        S::HeatingSupply => l.text("Verwarming aanvoer", "Heating supply"),
        S::HeatingReturn => l.text("Verwarming retour", "Heating return"),
        S::ColdWater => l.text("Koud water", "Cold water"),
        S::HotWater => l.text("Warm water", "Hot water"),
        S::Waste => l.text("Vuilwater", "Waste water"),
        S::RainWater => l.text("Hemelwater", "Rain water"),
        S::Gas => l.text("Gas", "Gas"),
        S::FireWater => l.text("Bluswater", "Fire water"),
        S::Power => l.text("Elektra", "Power"),
        S::Data => l.text("Data", "Data"),
    }
}

/// A kind of appliance in the strip, named in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appliance(pub bim_core::PointRole, pub &'static str);

impl std::fmt::Display for Appliance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// A kind of cast-in item in the strip, named in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CastInChoice(pub bim_core::CastInKind, pub &'static str);

impl std::fmt::Display for CastInChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// What a tool's next element gets.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Its type by id: a build-up (wall, slab), a steel profile's designation (column, beam) or a
    /// system type (curtain wall); `None`: sized by the values below.
    pub kind: Option<String>,
    /// A wall's or slab's thickness; a column's, beam's, object's, door's or window's width.
    pub width: f64,
    /// A column's or object's depth, a beam's profile height.
    pub depth: f64,
    /// A duct has a round section: its width is its diameter.
    pub round: bool,
    /// A wall's, column's, curtain wall's, object's, door's or window's height; a beam's top above
    /// its level. `None`: up to the next level.
    pub height: Option<f64>,
    /// How far above its level a wall, column, curtain wall or object stands and a slab's top
    /// lies.
    pub offset: f64,
    /// A window's sill.
    pub sill: f64,
    pub location: LocationLine,
    /// What of a run lies at `height`.
    pub level_on: LevelOn,
    /// A column's or beam's strength class (see `placement::grades`); `None`: not given.
    pub grade: Option<String>,
    /// What the Slab tool makes: a floor, a roof or a ceiling.
    pub role: bim_core::SlabRole,
    /// The service a duct, pipe or cable tray is drawn in, or an appliance is of; `None`: not given.
    pub service: Option<bim_core::Service>,
    /// What the Appliance tool places.
    pub appliance: bim_core::PointRole,
    /// What the Cast-in tool places.
    pub cast_in: bim_core::CastInKind,
    /// The neck of a hammerhead the Recess tool places.
    pub neck: bim_core::Neck,
    /// The Stair tool gives its stairs a railing.
    pub railing: bool,
    /// The Stair tool draws a spiral stair.
    pub spiral: bool,
    /// How many treads turn at each corner of a stair (0: a landing).
    pub winders: usize,
    /// The Door tool hangs its doors the other way: hinged at the end of their width. The Stair
    /// tool turns its spiral stairs to the right.
    pub mirrored: bool,
}

impl Settings {
    /// These settings for a duct with the section `round`: that section's usual size, of no type.
    pub fn with_section(self, round: bool) -> Self {
        use crate::app::kinds::modeller::base::{DUCT, ROUND_DUCT};
        let (width, depth) = if round { (ROUND_DUCT, ROUND_DUCT) } else { DUCT };
        Settings { round, width, depth, kind: None, ..self }
    }

    /// These settings for appliance `role`: its usual size and height above the level, of no
    /// type (the type was one of the kind before).
    pub fn of_appliance(self, role: bim_core::PointRole) -> Self {
        let (size, above) = role.usual();
        Settings { kind: None, width: size.x, depth: size.y, height: Some(size.z), offset: above, appliance: role, ..self }
    }

    /// These settings for cast-in item `kind`: its usual size, and a height above the level for
    /// where it is clicked on a wall in a plan.
    pub fn of_cast_in(self, kind: bim_core::CastInKind) -> Self {
        let size = kind.usual();
        Settings { width: size.x, depth: if kind.round() { size.x } else { size.y }, height: Some(size.z), round: kind.round(), offset: 1.0, cast_in: kind, ..self }
    }

    /// What a tool places when nothing was typed.
    pub fn default_for(tool: ModelTool) -> Self {
        let plain = |width: f64, depth: f64, height: Option<f64>| Settings { kind: None, width, depth, round: false, height, offset: 0.0, sill: 0.0, location: LocationLine::Centre, level_on: LevelOn::Centre, grade: None, role: bim_core::SlabRole::Floor, service: None, appliance: bim_core::PointRole::Radiator, cast_in: bim_core::CastInKind::Coupler, neck: bim_core::Neck::default(), railing: true, spiral: false, winders: 0, mirrored: false };
        use crate::app::kinds::modeller::element_props::DOOR;
use crate::app::kinds::modeller::element_props::WINDOW;
        use crate::app::kinds::modeller::base::BEAM;
use crate::app::kinds::modeller::base::CABLE_TRAY;
use crate::app::kinds::modeller::base::COLUMN;
use crate::app::kinds::modeller::base::DUCT;
use crate::app::kinds::modeller::base::OBJECT;
use crate::app::kinds::modeller::base::PILE;
use crate::app::kinds::modeller::base::PIPE;
use crate::app::kinds::modeller::base::SERVICE_HEIGHT;
use crate::app::kinds::modeller::base::SLAB_THICKNESS;
use crate::app::kinds::modeller::base::WALL_THICKNESS;
        match tool {
            ModelTool::Wall => plain(WALL_THICKNESS, 0.0, None),
            ModelTool::Slab => plain(SLAB_THICKNESS, 0.0, None),
            // a stair 1 m wide with treads of 250 mm, up to the next level, its steps counted
            ModelTool::Stair => plain(1.0, 0.25, None),
            ModelTool::Linear(kind) => match kind {
                bim_core::LinearKind::Column => plain(COLUMN, COLUMN, None),
                bim_core::LinearKind::Pile => plain(PILE.0, PILE.0, Some(PILE.1)),
                bim_core::LinearKind::Duct => plain(DUCT.0, DUCT.1, Some(SERVICE_HEIGHT)),
                bim_core::LinearKind::Pipe => plain(PIPE, PIPE, Some(SERVICE_HEIGHT)),
                bim_core::LinearKind::CableTray => plain(CABLE_TRAY.0, CABLE_TRAY.1, Some(SERVICE_HEIGHT)),
                _ => plain(BEAM.0, BEAM.1, None),
            },
            ModelTool::System => plain(0.0, 0.0, None),
            ModelTool::Point => plain(OBJECT.x, OBJECT.y, Some(OBJECT.z)),
            ModelTool::Appliance => Settings::default_for(ModelTool::Point).of_appliance(bim_core::PointRole::Radiator),
            ModelTool::CastIn => Settings::default_for(ModelTool::Point).of_cast_in(bim_core::CastInKind::Coupler),
            ModelTool::Recess => Settings::default_for(ModelTool::Point).of_cast_in(bim_core::CastInKind::Hammerhead),
            ModelTool::Door => plain(DOOR.0, 0.0, Some(DOOR.1)),
            // (an opening's depth is its draft)
            ModelTool::Window | ModelTool::Void => Settings { sill: WINDOW.2, ..plain(WINDOW.0, 0.0, Some(WINDOW.1)) },
        }
    }
}
