
/// What a level typed in the right pane is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelDatum {
    /// The project zero.
    Zero,
    /// NAP.
    Nap,
}

/// What becomes of the properties the user gives an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactChange {
    /// One more, to be named.
    Add,
    /// When it is built: its start and its finish.
    Planning,
    /// What it costs.
    Costs,
    Remove(usize),
    /// The project asks this property of every element of the kind, or no more.
    Ask(String, bool),
}

/// How the one that stops goes into the one that runs through, in a join of planar elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinInto {
    /// It stops at the face.
    Face,
    /// It is let in by a depth.
    Depth,
    /// Its core goes on to the core of the other.
    Core,
}

/// A value of a modelled element typed in the right pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementField {
    Name,
    /// How fast it may flow in a run that is sized by its flow (m/s).
    SpeedLimit,
    /// How much it may lose to friction there (Pa/m); empty: only the speed counts.
    FrictionLimit,
    /// How much a terminal of an installation takes or gives (m³/h); empty: not given.
    Flow,
    /// The loss factor of a fitting, and what an appliance loses of the pressure (Pa); empty: not
    /// given.
    LossFactor,
    PressureLoss,
    /// The number a fitting or an appliance is ordered by.
    Article,
    AxisLength,
    PileMark,
    /// A pile's type (the key of a pile type), and the cone resistance profile (a sounding's
    /// name) it is designed on, as text.
    PileKind,
    PileCone,
    /// A pile's head level and tip level, measured from the project zero or from NAP.
    PileHead(LevelDatum),
    PileTip(LevelDatum),
    /// A driving zone's driving level and tip level (measured from the project zero or from
    /// NAP) and the cone resistance profile it gives its piles.
    ZoneHead(LevelDatum),
    ZoneTip(LevelDatum),
    ZoneCone,
    /// A member's strength class (S235, C30/37), as text; empty: not given.
    Grade,
    /// A load on a floor (kN/m²).
    Load(bim_core::FloorLoad),
    /// A wall's, curtain wall's or object's height.
    Height,
    /// A wall's or slab's thickness, a curtain wall's panel thickness.
    Thickness,
    /// A wall's or curtain wall's base, a slab's top, an object's height above 0.
    Base,
    /// An object's or a rectangular profile's width, a curtain wall's member width.
    Width,
    /// An object's or a rectangular profile's depth (height for a profile), a curtain wall's
    /// member depth.
    Depth,
    /// A round profile's diameter.
    Diameter,
    /// An object's turn about the vertical, a member's roll about its axis (degrees).
    Turn,
    /// A curtain wall's spacing along its line and up.
    SpacingAlong,
    SpacingUp,
    /// An opening's distance from its wall's (or timber frame's) start, sill, width and height.
    /// Of an opening element: its sill above its level, its draft over the thickness of its wall
    /// (mm) and that as an angle (degrees), and the space around its door or window (mm).
    VoidSill,
    VoidDraft,
    VoidAngle,
    VoidClearance,
    /// Of the fire stop in a sleeve or an opening: how deep it is from each face (mm; empty: as
    /// deep as the hole), and how long it holds, as text.
    StopDepth,
    StopRating,
    /// How far the axis of a wall rises over the line between its ends (mm); empty: straight.
    Bow,
    /// Where the middle of an opening element is: along its wall, from the wall's start, or in the
    /// project of one through a floor (metres).
    VoidAlong,
    VoidX,
    VoidY,
    /// Of a recess (mm): its width along the edge, how far it reaches in, how deep it is, and the
    /// width and the length of its neck.
    RecessWidth,
    RecessReach,
    RecessDepth,
    RecessNeckWidth,
    RecessNeckLength,
    Along(usize),
    Sill(usize),
    OpeningWidth(usize),
    OpeningHeight(usize),
    /// An opening in a timber frame: how high its header is, and how many king studs and trimmers
    /// stand either side of it (one or two).
    OpeningHeader(usize),
    OpeningKings(usize),
    OpeningTrimmers(usize),
    /// A joint between two prefab units of a timber frame that the user asked for: how far from
    /// the frame's start it lies.
    Break(usize),
    /// A property the user gave the element, by its place among them: its name, and what it says.
    FactName(usize),
    FactValue(usize),
    /// What the elements selected say of a property the project asks of their kind, by its place
    /// among those.
    Asked(usize),
    /// The name of the system of building services the element is part of, and its colour as six
    /// hexadecimal digits; empty: those of its service.
    SystemName,
    SystemColour,
    /// How far beside a run the next one is drawn, centre to centre (millimetres; negative: to
    /// its right), and how many are drawn, each as far from the one before it.
    Beside,
    BesideCount,
    /// A grid line of a curtain wall's own grid: an upright one's distance from its start, a
    /// level one's height above its base.
    GridAlong(usize),
    GridUp(usize),
    /// How many steps a stair has.
    Risers,
    /// How many treads turn round the inner corner at each turn of a stair (0: a landing).
    Winders,
    /// Bend centre radius as a profile factor, or the branch / transition length in metres.
    BendFactor,
    FittingLength,
    /// The rotational stiffness of a connection (kNm/rad); empty when it is not known.
    Stiffness,
    /// An end plate's thickness, its margin past the profile, its bolts' and holes' diameter, and
    /// how many bolts in each row.
    PlateThickness,
    PlateMargin,
    Bolt,
    Hole,
    BoltRows,
    /// A size of a connector of the catalogue, as its field shows it (millimetres).
    Joint(bim_library::joint::Param),
    /// A concrete member's reinforcement: its cover, the number and diameter of its top and
    /// bottom bars, and its stirrups' diameter and spacing.
    Cover,
    /// The covers of a slab or a wall (see `bim_core::reinforcement::Cover`): under its top (a
    /// wall: its right face), above its underside (its left face), at its sides, and at a side
    /// with a cover of its own.
    CoverTop,
    CoverBottom,
    CoverSides,
    CoverSide(usize),
    /// A size of the area reinforcement of a slab.
    Area(usize, crate::app::kinds::modeller::rebar::AreaField),
    TopBars,
    TopBar,
    BottomBars,
    BottomBar,
    /// The bars up each side of a member's section: how many, and their diameter.
    SideBars,
    SideBar,
    Stirrup,
    StirrupSpacing,
    /// The diameter of the bars in the stirrups' corners of a stepped section.
    CornerBar,
    /// The nets of a slab or a wall: how far apart the bars of the bottom one and of the top one
    /// lie (their diameters are `BottomBar` and `TopBar`; no top net where that is 0).
    BottomSpacing,
    TopSpacing,
    /// A size of the cages round a wall's openings, as its field shows it (millimetres).
    Cage(bim_core::reinforcement::CageSize),
    /// An extra of the element's reinforcement (stirrups or bars over a stretch of a member,
    /// bars along a line in a slab), by its place among them: where its stretch starts and
    /// ends, its diameter, how many bars or how far apart, and how long a bar along a line is.
    ExtraFrom(usize),
    ExtraTo(usize),
    ExtraDiameter(usize),
    ExtraAmount(usize),
    ExtraLength(usize),
    /// How long the leg of a starter bar lying in the slab is.
    ExtraInto(usize),
    /// A base plate's bed of grout, and how deep its anchors reach.
    Grout,
    AnchorLength,
    /// How far from the joint a bevel cuts a line join's mitre off.
    Bevel,
    /// The gap a join keeps between two walls (0: they touch).
    JoinGap,
    /// How deep the one that stops goes into the other, and which layer of the first (0) and of the
    /// second (1) are the cores that meet (counted from 1).
    Rebate,
    CoreLayer(usize),
    /// The sizes of the profile along the edge of a join.
    EdgeWidth,
    EdgeHeight,
    /// How a slab rises from its eave (degrees), and which edge of its outline the eave is
    /// (counted from 1).
    Slope,
    Eave,
    /// A pipe's fall, as the n of 1:n (0: level): how far it runs for every metre it drops.
    Fall,
    /// The level of the inside bottom of a pipe or a duct at its start.
    Invert,
}

impl ElementField {
    /// Whether what is typed in the field waits until it is done: every size does, or 150 would
    /// first be 1. A name follows its letters, and the highest speed and friction are no part of the model.
    pub fn waits(self) -> bool {
        !matches!(self, ElementField::Name | ElementField::SpeedLimit | ElementField::FrictionLimit)
    }
}

/// A door's and a window's size and sill when added (metres).
pub const DOOR: (f64, f64, f64) = (0.9, 2.1, 0.0);

pub const WINDOW: (f64, f64, f64) = (1.2, 1.2, 0.9);
