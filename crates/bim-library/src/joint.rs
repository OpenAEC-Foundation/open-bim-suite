//! A connector: a parametric connection between one, two, three or four members, of steel,
//! timber or precast concrete, and the catalogue of them a project picks from.
//!
//! - **What it is** ([`Joint`]): a [`Form`] (an end plate, a gusset, a dovetail, a corbel ...),
//!   where its members meet ([`Place`]), how many members it takes, the material of its plates
//!   and its sizes. The kernel makes its parts from these (`bim_core::connector`); nothing of it
//!   is a fixed shape, so every size stays editable.
//! - **Its sizes** are [`Param`]s: each with a key, a name in Dutch and English and a [`Unit`].
//!   [`Joint::params`] lists the ones that say something for its form, in the order a pane shows
//!   them. Lengths are metres here, millimetres in the catalogue and in the interface.
//! - **The catalogue** (`data/connectors.json`) lists the connectors by key, group and names,
//!   with the sizes that differ from the form's own ([`Form::defaults`]).
//!
//! - **As a library's types**: each is a connection type of the library compiled in
//!   ([`crate::connection::connectors`]); a project has the ones it uses.
//!
//! The sizes are a detailer's starting sizes, not a checked structural design.

use crate::bolt::Size;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The catalogue as it is kept.
const CATALOGUE: &str = include_str!("../data/connectors.json");

macro_rules! words {
    ($(#[$about:meta])* $name:ident { $($variant:ident $key:literal $nl:literal $en:literal,)* }) => {
        $(#[$about])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant,)* }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant,)*];

            /// The word a file and the catalogue hold it by.
            pub fn key(self) -> &'static str {
                match self { $($name::$variant => $key,)* }
            }

            /// Its name in Dutch and in English.
            pub fn names(self) -> (&'static str, &'static str) {
                match self { $($name::$variant => ($nl, $en),)* }
            }

            pub fn of_key(key: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.key() == key)
            }
        }
    };
}

pub mod fit;
mod sizes;

words! {
    /// What a connector is.
    Form {
        EndPlate "end_plate" "Kopplaat" "End plate",
        FinPlate "fin_plate" "Lipplaat" "Fin plate",
        Cleats "cleats" "Hoekstalen" "Angle cleats",
        Seat "seat" "Oplegging op hoekstaal" "Seat angle",
        Welded "welded" "Gelast" "Welded",
        Gusset "gusset" "Schetsplaat" "Gusset plate",
        Splice "splice" "Stuik met kopplaten" "End plate splice",
        Cover "cover" "Stuik met lasplaten" "Cover plate splice",
        Node "node" "Knoopplaat" "Node plate",
        Foot "foot" "Voetplaat" "Base plate",
        Head "head" "Oplegging op kolomkop" "Bearing on a column head",
        Cap "cap" "Afdekplaat" "Cap plate",
        Stiffener "stiffener" "Schotten" "Stiffeners",
        Pin "pin" "Oogplaat" "Eye plate",
        Dovetail "dovetail" "Zwaluwstaart" "Dovetail",
        Tenon "tenon" "Pen en gat" "Mortise and tenon",
        Step "step" "Tandverbinding" "Step joint",
        Lap "lap" "Halfhout" "Halved joint",
        Birdsmouth "birdsmouth" "Keep" "Birdsmouth",
        Bracket "bracket" "Ingeslitste T-verbinder" "Slotted-in T bracket",
        Hanger "hanger" "Balkdrager" "Joist hanger",
        Angles "angles" "Hoekankers" "Angle brackets",
        Screws "screws" "Schroeven" "Screws",
        Rods "rods" "Stekken" "Dowels",
        Corbel "corbel" "Console" "Corbel",
        Socket "socket" "Kelk" "Socket",
        Embedded "embedded" "Instortplaten" "Cast-in plates",
        Loops "loops" "Lussen in een natte knoop" "Loops in a cast joint",
        Insert "insert" "Verborgen stalen console" "Hidden steel corbel",
        Hammer "hammer" "Hamerkopsparing" "Hammerhead recess",
        Slot "slot" "Sleufsparing met koppelstaaf" "Slot with a coupling bar",
        Ducts "ducts" "Stekken in gaines" "Starter bars in grouted ducts",
        Infill "infill" "Gestorte strook op de oplegging" "Cast strip on the support",
        SeamBar "seam_bar" "Koppelstaaf in de voeg" "Coupling bar in the joint",
        WeldPlates "weld_plates" "Gelaste koppelplaten" "Welded coupling plates",
        WallSeam "wall_seam" "Gestorte wandvoeg met lussen" "Cast wall joint with loops",
        CrossBars "cross_bars" "Bijlegstaven over de naad" "Bars across the joint",
    }
}

words! {
    /// Where the members of a connector meet: what it is made for.
    Place {
        End "end" "Eind van een staaf" "End of a member",
        ColumnFlange "column_flange" "Ligger op kolomflens" "Beam to column flange",
        ColumnWeb "column_web" "Ligger op kolomlijf" "Beam to column web",
        BeamToBeam "beam_to_beam" "Ligger op ligger" "Beam to beam",
        Knee "knee" "Hoek van een portaal" "Portal knee",
        Line "line" "In elkaars verlengde" "In one line",
        Brace "brace" "Schoor" "Brace",
        Truss "truss" "Vakwerkknoop" "Truss node",
        Base "base" "Kolomvoet" "Column base",
        Top "top" "Op een kolomkop" "On a column head",
        Seam "seam" "Naad tussen platen of wanden" "Joint between slabs or walls",
        Bearing "bearing" "Vloer op een wand of balk" "Floor on a wall or beam",
        Stack "stack" "Wand op wand" "Wall on wall",
    }
}

words! {
    /// The material of a connector's own plates and brackets.
    Metal {
        Steel "steel" "staal" "steel",
        Aluminium "aluminium" "aluminium" "aluminium",
        Hardwood "hardwood" "hardhout" "hardwood",
    }
}

words! {
    /// The material of the members it joins: the part of the catalogue it is in.
    Material {
        Steel "steel" "Staal" "Steel",
        Timber "timber" "Hout" "Timber",
        Precast "precast" "Prefab beton" "Precast concrete",
    }
}

/// What a size is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Metres, shown in millimetres.
    Length,
    Degrees,
    Count,
    /// 0 or 1.
    Switch,
    /// One of [`Param::choices`], by its number.
    Choice,
}

macro_rules! params {
    ($($variant:ident $key:literal $unit:ident $nl:literal $en:literal,)*) => {
        /// A size of a connector.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Param { $($variant,)* }

        impl Param {
            pub const ALL: &'static [Param] = &[$(Param::$variant,)*];

            pub fn key(self) -> &'static str {
                match self { $(Param::$variant => $key,)* }
            }

            pub fn names(self) -> (&'static str, &'static str) {
                match self { $(Param::$variant => ($nl, $en),)* }
            }

            pub fn unit(self) -> Unit {
                match self { $(Param::$variant => Unit::$unit,)* }
            }
        }

        /// How many sizes there are.
        const COUNT: usize = [$(Param::$variant,)*].len();
    };
}

params! {
    Thickness "thickness" Length "Plaatdikte" "Plate thickness",
    Top "top" Length "Boven het profiel uit" "Past the profile, above",
    Bottom "bottom" Length "Onder het profiel uit" "Past the profile, below",
    Side "side" Length "Naast het profiel uit" "Past the profile, beside",
    Rows "rows" Count "Bouten in de hoogte" "Bolts along the height",
    Columns "columns" Count "Bouten in de breedte" "Bolts across",
    Bolt "bolt" Length "Boutdiameter" "Bolt diameter",
    Hole "hole" Length "Gatdiameter" "Hole diameter",
    BoltGrade "bolt_grade" Choice "Boutklasse" "Bolt class",
    Washers "washers" Choice "Ringen" "Washers",
    BoltTurn "bolt_turn" Switch "Kop aan de andere kant" "Head on the other side",
    Blind "blind" Switch "Blindbouten (van één kant)" "Blind bolts (from one side)",
    Pitch "pitch" Length "Hart op hart" "Pitch",
    Edge "edge" Length "Randafstand" "Edge distance",
    Gauge "gauge" Length "Boutmaat in de breedte" "Gauge",
    Gap "gap" Length "Speling" "Gap",
    Weld "weld" Length "Lasdikte (a)" "Weld throat (a)",
    Sides "sides" Count "Aantal zijden" "Sides",
    Leg "leg" Length "Been" "Leg",
    Haunch "haunch" Length "Voutelengte" "Haunch length",
    HaunchDepth "haunch_depth" Length "Voutehoogte" "Haunch depth",
    HaunchBoth "haunch_both" Switch "Voute ook boven" "Haunch above too",
    Stiffeners "stiffeners" Count "Schotten (paren)" "Stiffeners (pairs)",
    Doubler "doubler" Length "Lijfplaat" "Web doubler",
    Ribs "ribs" Count "Ribben (paren)" "Ribs (pairs)",
    RibHeight "rib_height" Length "Ribhoogte" "Rib height",
    PlateRibs "plate_ribs" Count "Ribben op de kopplaat (0, 1, 2)" "Ribs on the end plate (0, 1, 2)",
    RibLength "rib_length" Length "Riblengte (0 = onder 30°)" "Rib length (0 = at 30°)",
    RibThickness "rib_thickness" Length "Ribdikte (0 = als het lijf)" "Rib thickness (0 = as the web)",
    Flanges "flanges" Count "Flensplaten (0, 1, 2)" "Flange plates (0, 1, 2)",
    BraceBolts "brace_bolts" Count "Bouten per schoor" "Bolts per brace",
    Slotted "slotted" Switch "Plaat in een zaagsnede" "Plate in a slot",
    Corner "corner" Switch "Ook aan de ligger" "On the beam too",
    Round "round" Switch "Ronde plaat" "Round plate",
    AtStart "at_start" Switch "Andere eind" "Other end",
    Offset "offset" Length "Vanaf het eind" "From the end",
    Length "length" Length "Lengte" "Length",
    Grout "grout" Length "Ondersabeling" "Grout",
    Key "key" Length "Afschuifnok" "Shear key",
    Width "width" Length "Breedte" "Width",
    Height "height" Length "Hoogte" "Height",
    Depth "depth" Length "Diepte" "Depth",
    Flare "flare" Length "Verbreding per zijde" "Flare on each side",
    Clearance "clearance" Length "Passing" "Clearance",
    Angle "angle" Degrees "Hoek" "Angle",
    Tapered "tapered" Switch "Schuine las" "Scarfed",
    Notch "notch" Switch "Tandoplegging" "Dapped end",
    Number "number" Count "Aantal" "Number",
    Seam "seam" Count "Voeg in de vloer (0 = elke)" "Joint in the floor (0 = each)",
    Neck "neck" Length "Halsbreedte" "Neck width",
    NeckLength "neck_length" Length "Halslengte" "Neck length",
    HeadLength "head_length" Length "Hamerkop, lengte" "Head length",
    HeadWidth "head_width" Length "Hamerkop, breedte" "Head width",
    Stirrups "stirrups" Count "Beugels" "Stirrups",
    Stirrup "stirrup" Length "Beugeldiameter" "Stirrup diameter",
    Bar "bar" Length "Staafdiameter" "Bar diameter",
    Cover "cover" Length "Dekking" "Cover",
    Anchor "anchor" Length "Verankering" "Anchorage",
    RingBars "ring_bars" Count "Randstaven" "Edge bars",
    Ring "ring" Length "Diameter randstaven" "Edge bar diameter",
    Strip "strip" Length "Oplegstrook" "Bearing strip",
    Duct "duct" Length "Gainediameter" "Duct diameter",
    Inset "inset" Length "Hart uit de buitenkant" "Centre from the outside",
    Flip "flip" Switch "Andere zijde" "Other side",
}

impl Param {
    /// What there is to pick from, in Dutch and in English: the value is the number in this list.
    /// Empty for a size that is typed.
    pub fn choices(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Param::BoltGrade => &[
                ("8.8", "8.8"),
                ("4.6", "4.6"),
                ("5.6", "5.6"),
                ("10.9", "10.9"),
                ("10.9 HV, voorgespannen", "10.9 HV, preloaded"),
                ("Roestvast A2-70", "Stainless A2-70"),
                ("Roestvast A4-80", "Stainless A4-80"),
            ],
            Param::Washers => &[("Onder kop en moer", "Under head and nut"), ("Alleen onder de moer", "Under the nut only"), ("Geen", "None")],
            _ => &[],
        }
    }
}

/// With how many elements a cast strip on a support is made at most: the support, the floors on
/// it and what stands through them.
pub const MOST_ON_SUPPORT: u8 = 24;

/// A connector: its form, what it is made for and its sizes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "Kept", into = "Kept")]
pub struct Joint {
    pub form: Form,
    pub place: Place,
    /// How many members it joins: 1 to 4, for a cast strip on a support up to [`MOST_ON_SUPPORT`].
    pub members: u8,
    /// The material of the members it is made for.
    pub of: Material,
    /// The material of its own plates.
    pub metal: Metal,
    values: [f64; COUNT],
}

/// A connector as a file holds it: the sizes by their keys, those that are 0 left out.
#[derive(Serialize, Deserialize)]
struct Kept {
    form: Form,
    place: Place,
    members: u8,
    of: Material,
    metal: Metal,
    #[serde(default)]
    sizes: BTreeMap<String, f64>,
}

impl From<Kept> for Joint {
    fn from(k: Kept) -> Self {
        let mut values = [0.0; COUNT];
        for p in Param::ALL {
            values[*p as usize] = k.sizes.get(p.key()).copied().unwrap_or(0.0);
        }
        Joint { form: k.form, place: k.place, members: k.members, of: k.of, metal: k.metal, values }
    }
}

impl From<Joint> for Kept {
    fn from(j: Joint) -> Self {
        let sizes = Param::ALL.iter().filter(|p| j.get(**p) != 0.0).map(|p| (p.key().to_string(), j.get(*p))).collect();
        Kept { form: j.form, place: j.place, members: j.members, of: j.of, metal: j.metal, sizes }
    }
}

impl Form {
    /// The sizes a connector of this form starts with, lengths in millimetres.
    fn defaults(self) -> &'static [(Param, f64)] {
        use Param::*;
        match self {
            Form::EndPlate => &[(Thickness, 15.0), (Rows, 2.0), (Columns, 2.0), (Bolt, 20.0), (Hole, 22.0), (Weld, 5.0)],
            Form::FinPlate => &[(Thickness, 10.0), (Rows, 3.0), (Columns, 1.0), (Bolt, 20.0), (Hole, 22.0), (Pitch, 70.0), (Edge, 40.0), (Gap, 10.0), (Sides, 1.0), (Weld, 5.0)],
            Form::Cleats => &[(Thickness, 10.0), (Leg, 90.0), (Rows, 3.0), (Bolt, 20.0), (Hole, 22.0), (Pitch, 70.0), (Edge, 40.0), (Gap, 10.0), (Sides, 2.0)],
            Form::Seat => &[(Thickness, 12.0), (Leg, 120.0), (Bolt, 20.0), (Hole, 22.0), (Edge, 40.0), (Gap, 10.0), (Sides, 1.0)],
            Form::Welded => &[(Weld, 6.0)],
            Form::Gusset => &[(Thickness, 10.0), (BraceBolts, 2.0), (Bolt, 20.0), (Hole, 22.0), (Pitch, 70.0), (Edge, 40.0), (Gap, 20.0), (Sides, 1.0), (Weld, 5.0)],
            Form::Splice => &[(Thickness, 20.0), (Rows, 2.0), (Columns, 2.0), (Bolt, 20.0), (Hole, 22.0), (Weld, 5.0)],
            Form::Cover => &[(Thickness, 10.0), (Rows, 3.0), (Columns, 3.0), (Bolt, 20.0), (Hole, 22.0), (Pitch, 70.0), (Edge, 40.0), (Gap, 10.0), (Sides, 2.0)],
            Form::Node => &[(Thickness, 12.0), (Rows, 2.0), (Bolt, 20.0), (Hole, 22.0), (Pitch, 70.0), (Edge, 40.0), (Gap, 20.0), (Sides, 1.0)],
            Form::Foot => &[(Thickness, 25.0), (Top, 80.0), (Side, 80.0), (Rows, 2.0), (Columns, 2.0), (Bolt, 24.0), (Hole, 30.0), (Length, 400.0), (Grout, 30.0), (Weld, 6.0)],
            Form::Head => &[(Thickness, 15.0), (Top, 0.0), (Side, 20.0), (Bolt, 20.0), (Hole, 22.0), (Gap, 10.0), (Gauge, 100.0), (Weld, 5.0)],
            Form::Cap => &[(Thickness, 10.0), (Weld, 4.0)],
            Form::Stiffener => &[(Thickness, 10.0), (Rows, 1.0), (Pitch, 150.0), (Offset, 200.0), (Weld, 4.0)],
            Form::Pin => &[(Thickness, 20.0), (Length, 120.0), (Hole, 32.0), (Sides, 1.0), (Weld, 6.0)],
            Form::Dovetail => &[(Width, 60.0), (Height, 160.0), (Depth, 28.0), (Flare, 10.0), (Clearance, 1.0)],
            Form::Tenon => &[(Width, 40.0), (Height, 140.0), (Depth, 70.0), (Clearance, 1.0)],
            Form::Step => &[(Depth, 30.0)],
            Form::Lap => &[(Length, 300.0), (Rows, 2.0), (Bolt, 12.0), (Hole, 13.0)],
            Form::Birdsmouth => &[(Bolt, 8.0), (Depth, 80.0), (Columns, 1.0)],
            Form::Bracket => &[(Thickness, 6.0), (Width, 80.0), (Height, 160.0), (Length, 100.0), (Rows, 4.0), (Columns, 2.0), (Bolt, 8.0), (Hole, 8.0), (Depth, 100.0), (Edge, 20.0), (BraceBolts, 4.0), (Gap, 2.0)],
            Form::Hanger => &[(Thickness, 2.0), (Length, 80.0), (Height, 160.0), (Leg, 40.0), (Rows, 5.0), (Bolt, 4.0), (Depth, 40.0), (Gap, 2.0)],
            Form::Angles => &[(Thickness, 3.0), (Leg, 90.0), (Height, 90.0), (Rows, 4.0), (Bolt, 5.0), (Depth, 50.0), (Gap, 0.0), (Sides, 2.0)],
            Form::Screws => &[(Bolt, 8.0), (Length, 240.0), (Columns, 2.0), (Gauge, 40.0), (Rows, 1.0), (Pitch, 60.0), (Angle, 45.0)],
            Form::Rods => &[(Bolt, 16.0), (Hole, 20.0), (Length, 400.0), (Rows, 2.0), (Columns, 2.0), (Edge, 50.0)],
            Form::Corbel => &[(Length, 250.0), (Height, 300.0), (Thickness, 10.0), (Columns, 1.0), (Bolt, 25.0), (Hole, 50.0), (Gap, 20.0)],
            Form::Socket => &[(Depth, 600.0), (Width, 200.0), (Gap, 50.0)],
            Form::Embedded => &[(Thickness, 12.0), (Width, 150.0), (Height, 150.0), (Bolt, 12.0), (Length, 150.0), (Gap, 20.0), (Weld, 5.0)],
            Form::Loops => &[(Bolt, 12.0), (Length, 300.0), (Rows, 3.0), (Pitch, 120.0), (Gap, 200.0), (Edge, 40.0)],
            Form::Insert => &[(Width, 60.0), (Height, 120.0), (Length, 200.0), (Depth, 200.0), (Gap, 20.0), (Thickness, 10.0)],
            Form::Hammer => &[(Number, 1.0), (Pitch, 1200.0), (Neck, 150.0), (NeckLength, 115.0), (HeadLength, 450.0), (HeadWidth, 100.0), (Depth, 150.0), (Sides, 2.0), (Stirrups, 2.0), (Stirrup, 12.0), (Bar, 8.0), (Length, 440.0), (Cover, 20.0), (Anchor, 100.0)],
            Form::Slot => &[(Number, 2.0), (Pitch, 600.0), (Width, 100.0), (Length, 600.0), (Depth, 120.0), (Bar, 12.0), (Cover, 25.0), (RingBars, 3.0), (Ring, 16.0), (Strip, 40.0)],
            Form::Ducts => &[(Pitch, 800.0), (Edge, 120.0), (Bar, 20.0), (Duct, 60.0), (Length, 650.0), (Anchor, 550.0)],
            Form::Infill => &[(RingBars, 4.0), (Ring, 16.0), (Stirrup, 6.0), (Pitch, 300.0), (Cover, 25.0)],
            Form::SeamBar => &[(Number, 1.0), (Pitch, 2400.0), (Bar, 12.0), (Length, 1200.0), (Height, 80.0)],
            Form::WeldPlates => &[(Number, 2.0), (Width, 100.0), (Height, 200.0), (Thickness, 10.0), (Sides, 1.0)],
            Form::WallSeam => &[(Width, 120.0), (Pitch, 400.0), (Stirrup, 8.0), (Length, 300.0), (Ring, 12.0), (Cover, 30.0)],
            Form::CrossBars => &[(Bar, 8.0), (Pitch, 200.0), (Length, 1000.0), (Height, 60.0)],
        }
    }

    /// The sizes that say something for this form, in the order a pane shows them.
    fn sizes(self) -> &'static [Param] {
        use Param::*;
        match self {
            Form::EndPlate => &[Thickness, Top, Bottom, Side, Rows, Columns, Gauge, Bolt, Hole, Weld, PlateRibs, RibLength, RibThickness, Haunch, HaunchDepth, HaunchBoth, Stiffeners, Doubler],
            Form::FinPlate => &[Thickness, Rows, Columns, Pitch, Edge, Gap, Bolt, Hole, Sides, Weld, Stiffeners],
            Form::Cleats => &[Thickness, Leg, Rows, Pitch, Edge, Gap, Bolt, Hole, Sides],
            Form::Seat => &[Thickness, Leg, Edge, Gauge, Gap, Bolt, Hole, Sides, Ribs, Stiffeners],
            Form::Welded => &[Weld, Haunch, HaunchDepth, HaunchBoth, Stiffeners, Doubler, Thickness],
            Form::Gusset => &[Thickness, BraceBolts, Pitch, Edge, Gap, Bolt, Hole, Sides, Slotted, Corner, Weld],
            Form::Splice => &[Thickness, Top, Bottom, Side, Rows, Columns, Gauge, Bolt, Hole, Weld, PlateRibs, RibLength, RibThickness, Round],
            Form::Cover => &[Thickness, Rows, Columns, Pitch, Edge, Gap, Bolt, Hole, Sides, Flanges, Gauge],
            Form::Node => &[Thickness, Rows, Pitch, Edge, Gap, Bolt, Hole, Sides, Slotted],
            Form::Foot => &[Thickness, Top, Side, Rows, Columns, Gauge, Bolt, Hole, Length, Grout, Weld, Ribs, RibHeight, Key, Round, Slotted, Height, BraceBolts, Gap, AtStart],
            Form::Head => &[Thickness, Side, Gap, Gauge, Columns, Bolt, Hole, Length, Weld, Stiffeners],
            Form::Cap => &[Thickness, Top, Side, Rows, Columns, Bolt, Hole, Weld, Round, AtStart],
            Form::Stiffener => &[Thickness, Rows, Pitch, Offset, Weld, AtStart],
            Form::Pin => &[Thickness, Length, Hole, Sides, Slotted, Weld, AtStart],
            Form::Dovetail => &[Width, Height, Depth, Flare, Clearance],
            Form::Tenon => &[Width, Height, Depth, Clearance, Rows, Bolt],
            Form::Step => &[Depth, Bolt],
            Form::Lap => &[Length, Tapered, Height, Flip, Gap, Thickness, Rows, Columns, Gauge, Bolt, Hole, Anchor],
            Form::Birdsmouth => &[Bolt, Depth, Columns, Gauge],
            Form::Bracket => &[Thickness, Width, Height, Length, BraceBolts, Bolt, Rows, Columns, Depth, Edge, Gap],
            Form::Hanger => &[Thickness, Length, Height, Leg, Rows, Bolt, Depth, Gap],
            Form::Angles => &[Thickness, Leg, Height, Rows, Bolt, Depth, Gap, Sides],
            Form::Screws => &[Bolt, Length, Rows, Pitch, Columns, Gauge, Angle],
            Form::Rods => &[Bolt, Hole, Length, Rows, Columns, Edge, Gap, Thickness],
            Form::Corbel => &[Length, Height, Width, Tapered, Notch, Thickness, Columns, Gauge, Bolt, Hole, Gap],
            Form::Socket => &[Depth, Width, Gap],
            Form::Embedded => &[Thickness, Width, Height, Bolt, Length, Gap, Weld, Sides],
            Form::Loops => &[Bolt, Length, Rows, Pitch, Edge, Gap],
            Form::Insert => &[Width, Height, Length, Depth, Thickness, Gap],
            Form::Hammer => &[Number, Pitch, Offset, Seam, Sides, Neck, NeckLength, HeadLength, HeadWidth, Depth, Stirrups, Stirrup, Bar, Length, Cover, Anchor],
            Form::Slot => &[Number, Pitch, Offset, Width, Length, Depth, Bar, Cover, RingBars, Ring, Strip, Anchor],
            Form::Ducts => &[Pitch, Edge, Inset, Flip, Bar, Duct, Length, Anchor],
            Form::Infill => &[RingBars, Ring, Stirrup, Pitch, Cover],
            Form::SeamBar => &[Number, Pitch, Offset, Seam, Bar, Length, Height],
            Form::WeldPlates => &[Number, Width, Height, Thickness, Sides],
            Form::WallSeam => &[Width, Pitch, Stirrup, Length, Ring, Cover],
            Form::CrossBars => &[Seam, Bar, Pitch, Length, Height],
        }
    }
}

impl Joint {
    /// A connector of `form` with the form's own sizes.
    pub fn new(form: Form, place: Place, members: u8, of: Material) -> Self {
        let mut joint = Joint { form, place, members, of, metal: Metal::Steel, values: [0.0; COUNT] };
        for (p, v) in form.defaults() {
            joint.values[*p as usize] = if p.unit() == Unit::Length { v / 1000.0 } else { *v };
        }
        joint
    }

    /// A size: metres, degrees, a count, or 0 or 1.
    pub fn get(&self, p: Param) -> f64 {
        self.values[p as usize]
    }

    pub fn count(&self, p: Param) -> usize {
        self.get(p).round().max(0.0) as usize
    }

    pub fn on(&self, p: Param) -> bool {
        self.get(p) >= 0.5
    }

    /// The connector with `p` set, whatever the value: [`Joint::check`] says whether it holds.
    pub fn with(mut self, p: Param, value: f64) -> Self {
        self.values[p as usize] = value;
        self
    }

    /// The same connector for `members` members.
    pub fn joining(self, members: u8) -> Self {
        Joint { members, ..self }
    }

    /// The connector with `p` as typed (`shown`: millimetres for a length); none for what the
    /// size cannot be.
    pub fn typed(self, p: Param, shown: f64) -> Option<Self> {
        let value = match p.unit() {
            Unit::Length => shown / 1000.0,
            Unit::Count | Unit::Choice if shown.fract() != 0.0 => return None,
            _ => shown,
        };
        // a hole follows its bolt: with the usual clearance if it had that, else as much wider
        // as it was
        let mut set = self.with(p, value);
        let (bolt, hole) = (self.get(Param::Bolt), self.get(Param::Hole));
        let usual = |j: &Joint, d: f64| if j.blind() { Size::blind_hole(d) } else { Size::of(d).filter(|_| j.bolted()).map(|_| Size::hole(d)) };
        if p == Param::Bolt && hole > 0.0 {
            let wide = match (usual(&self, bolt), usual(&self, value)) {
                (Some(before), Some(after)) if (hole - before).abs() < 1e-6 => after,
                _ => value + (hole - bolt).max(0.0),
            };
            set = set.with(Param::Hole, wide);
        }
        // the sleeve of a blind bolt needs a wider hole than a bolt with a nut
        if p == Param::Blind && set.blind() != self.blind() {
            set = set.with(Param::Hole, usual(&set, bolt).unwrap_or(hole));
        }
        set.check().is_ok().then_some(set)
    }

    /// A size as it is shown: millimetres for a length.
    pub fn shown(&self, p: Param) -> f64 {
        let v = self.get(p);
        if p.unit() == Unit::Length { (v * 1e5).round() / 100.0 } else { v }
    }

    /// Whether it has bolts with a nut and washers, of a metric size and a class; not dowels,
    /// screws or bars.
    pub fn bolted(&self) -> bool {
        match self.form {
            Form::EndPlate | Form::FinPlate | Form::Cleats | Form::Seat | Form::Gusset | Form::Splice | Form::Cover | Form::Node | Form::Foot => true,
            Form::Head | Form::Lap => self.of != Material::Precast,
            Form::Step => self.get(Param::Bolt) > 0.0,
            _ => false,
        }
    }

    /// Whether its bolts are set from one side, for the wall of a tube.
    pub fn blind(&self) -> bool {
        self.form == Form::EndPlate && self.on(Param::Blind)
    }

    /// Whether its bolts can be a preloaded set: one is not made in every size, nor as an anchor
    /// or a blind bolt.
    pub fn preloadable(&self) -> bool {
        self.form != Form::Foot && !self.blind() && Size::of(self.get(Param::Bolt)).is_some_and(|s| s.preloaded.is_some())
    }

    /// The sizes that say something for it, in the order a pane shows them.
    pub fn params(&self) -> Vec<Param> {
        let mut all = self.form.sizes().to_vec();
        // a halved joint of timber has bolts, one of precast beams a seat, a bed and starter bars
        if self.form == Form::Lap {
            let timber = [Param::Length, Param::Tapered, Param::Rows, Param::Bolt, Param::Hole];
            all.retain(|p| if self.of == Material::Precast { *p != Param::Tapered } else { timber.contains(p) });
        }
        // what bolt it is, after its size; an anchor has no head to turn, and on timber the
        // washers are what they must be
        if self.bolted() {
            let after = all.iter().position(|p| *p == Param::Hole).or(all.iter().position(|p| *p == Param::Bolt)).map_or(all.len(), |k| k + 1);
            let more: &[Param] = match self.form {
                Form::Step => &[Param::BoltGrade],
                Form::Lap => &[Param::BoltGrade, Param::BoltTurn],
                Form::Foot => &[Param::BoltGrade, Param::Washers],
                Form::EndPlate => &[Param::BoltGrade, Param::Blind, Param::Washers, Param::BoltTurn],
                _ => &[Param::BoltGrade, Param::Washers, Param::BoltTurn],
            };
            all.splice(after..after, more.iter().copied());
        }
        // a brace beside the beams of a joint: its bolts on its own gusset
        if self.members > 2 && matches!(self.form, Form::EndPlate | Form::FinPlate | Form::Cleats | Form::Welded) {
            all.push(Param::BraceBolts);
        }
        all
    }

    /// Whether its sizes can be: none negative but the plate past the profile, bolts between 2
    /// and 64 mm in holes no smaller, plates at most 100 mm thick, counts of at most 12, and
    /// nothing over 3 m. Of recesses along a joint there may be 60.
    pub fn check(&self) -> Result<(), &'static str> {
        use Param::*;
        // a strip on a support takes all that lies on it
        if self.form == Form::Infill && (2..=MOST_ON_SUPPORT).contains(&self.members) {
            return Ok(());
        }
        if !(1..=4).contains(&self.members) {
            return Err("one to four members");
        }
        for p in self.params() {
            let v = self.get(p);
            let least = if matches!(p, Top | Bottom | Side) { -0.3 } else { 0.0 };
            let most = match p.unit() {
                Unit::Length => 3.0,
                Unit::Degrees => 90.0,
                Unit::Count if matches!(p, Number | Seam) => 60.0,
                Unit::Count => 12.0,
                Unit::Switch => 1.0,
                Unit::Choice => p.choices().len() as f64 - 1.0,
            };
            if !v.is_finite() || v < least || v > most {
                return Err("a size out of range");
            }
        }
        if self.form.sizes().contains(&Thickness) && self.get(Thickness) > 0.1 {
            return Err("a plate at most 100 mm thick");
        }
        if self.get(Bolt) != 0.0 && !(0.002..=0.064).contains(&self.get(Bolt)) {
            return Err("bolts between 2 and 64 mm");
        }
        if self.bolted() && self.get(Bolt) > 0.0 && self.get(BoltGrade) == crate::bolt::Grade::Hv.code() && !self.preloadable() {
            return Err("a preloaded set in a size it is made in");
        }
        if self.blind() && Size::blind_hole(self.get(Bolt)).is_none_or(|hole| self.get(Hole) < hole - 1e-9) {
            return Err("a blind bolt of 8 to 24 mm, in a hole its sleeve goes through");
        }
        if self.get(Hole) > 0.0 && self.get(Hole) < self.get(Bolt) - 1e-9 {
            return Err("holes no smaller than the bolts");
        }
        Ok(())
    }
}

/// A connector of the catalogue: its key, the group it is listed in, its names and what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub key: String,
    pub nl: String,
    pub en: String,
    pub joint: Joint,
}

/// A line of the catalogue: sizes in millimetres, degrees and counts, those that differ from the
/// form's own.
#[derive(Deserialize)]
struct Line {
    key: String,
    nl: String,
    en: String,
    form: Form,
    place: Place,
    members: u8,
    of: Material,
    #[serde(default)]
    metal: Option<Metal>,
    #[serde(default)]
    sizes: BTreeMap<String, f64>,
}

/// The catalogue read from `text`, or what is wrong with it.
pub fn read(text: &str) -> Result<Vec<Entry>, String> {
    let lines: Vec<Line> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    lines
        .into_iter()
        .map(|line| {
            let mut joint = Joint::new(line.form, line.place, line.members, line.of);
            joint.metal = line.metal.unwrap_or(Metal::Steel);
            for (key, v) in &line.sizes {
                let p = Param::ALL.iter().copied().find(|p| p.key() == key).ok_or(format!("{}: no size {key}", line.key))?;
                if !joint.params().contains(&p) {
                    return Err(format!("{}: {key} says nothing for {}", line.key, line.form.key()));
                }
                joint = joint.with(p, if p.unit() == Unit::Length { v / 1000.0 } else { *v });
            }
            joint.check().map_err(|why| format!("{}: {why}", line.key))?;
            Ok(Entry { key: line.key, nl: line.nl, en: line.en, joint })
        })
        .collect()
}

/// The connectors of the catalogue, in its order.
pub fn catalogue() -> &'static [Entry] {
    static READ: OnceLock<Vec<Entry>> = OnceLock::new();
    READ.get_or_init(|| read(CATALOGUE).expect("the connector catalogue"))
}

/// The connector of the catalogue with `key`.
pub fn entry(key: &str) -> Option<&'static Entry> {
    catalogue().iter().find(|e| e.key == key)
}

/// The connectors that are for `members` members (any number without) of `of`, whose names,
/// form or place hold every word of `typed`.
pub fn find(members: Option<u8>, of: Option<Material>, typed: &str) -> Vec<&'static Entry> {
    let words: Vec<String> = typed.split_whitespace().map(str::to_lowercase).collect();
    catalogue()
        .iter()
        .filter(|e| members.is_none_or(|n| e.joint.members == n) && of.is_none_or(|m| e.joint.of == m))
        .filter(|e| {
            let (form, place) = (e.joint.form.names(), e.joint.place.names());
            let text = format!("{} {} {} {} {} {} {}", e.nl, e.en, form.0, form.1, place.0, place.1, e.joint.metal.key()).to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_catalogue_has_connectors_of_steel_of_timber_and_of_precast_concrete() {
        let all = read(CATALOGUE).unwrap();
        let of = |m: Material| all.iter().filter(|e| e.joint.of == m).count();
        assert_eq!((of(Material::Steel), of(Material::Timber), of(Material::Precast)), (112, 25, 30));
        assert_eq!(all.iter().map(|e| &e.key).collect::<HashSet<_>>().len(), all.len(), "a key once");
        assert_eq!(all.iter().map(|e| &e.nl).collect::<HashSet<_>>().len(), all.len(), "a Dutch name once");
        assert_eq!(all.iter().map(|e| &e.en).collect::<HashSet<_>>().len(), all.len(), "an English name once");
        // no two are the same connector under another name
        for (k, a) in all.iter().enumerate() {
            assert!(all[..k].iter().all(|b| b.joint != a.joint), "{} is there already", a.key);
        }
        for n in 1..=4 {
            assert!(all.iter().filter(|e| e.joint.of == Material::Steel && e.joint.members == n).count() >= 10, "{n} members");
        }
    }

    #[test]
    fn a_connector_is_found_by_words_and_by_how_many_members_it_joins() {
        let dovetails = find(None, None, "zwaluwstaart");
        assert!(!dovetails.is_empty() && dovetails.iter().all(|e| e.joint.form == Form::Dovetail));
        assert!(find(Some(2), Some(Material::Timber), "aluminium").iter().all(|e| e.joint.metal == Metal::Aluminium));
        assert!(!find(Some(2), Some(Material::Timber), "aluminium").is_empty());
        assert!(find(Some(1), None, "").iter().all(|e| e.joint.members == 1));
        assert!(find(None, None, "no such thing").is_empty());
    }

    #[test]
    fn a_size_is_typed_in_millimetres_and_a_hole_follows_its_bolt() {
        let joint = Joint::new(Form::EndPlate, Place::ColumnFlange, 2, Material::Steel);
        let thick = joint.typed(Param::Thickness, 20.0).unwrap();
        assert_eq!((thick.get(Param::Thickness), thick.shown(Param::Thickness)), (0.02, 20.0));
        let m24 = joint.typed(Param::Bolt, 24.0).unwrap();
        assert!((m24.get(Param::Hole) - 0.026).abs() < 1e-12);
        // of a larger one the hole has more clearance, as EN 1090-2 says; an anchor keeps its own
        assert!((joint.typed(Param::Bolt, 30.0).unwrap().get(Param::Hole) - 0.033).abs() < 1e-12);
        let foot = Joint::new(Form::Foot, Place::Base, 1, Material::Steel);
        assert!((foot.typed(Param::Bolt, 30.0).unwrap().get(Param::Hole) - 0.036).abs() < 1e-12);
        // a class is picked by its number, and there are as many as the bolts know
        assert_eq!(Param::BoltGrade.choices().len(), crate::bolt::Grade::ALL.len());
        for grade in crate::bolt::Grade::ALL {
            assert!(Param::BoltGrade.choices()[grade.code() as usize].1.contains(grade.name()), "{}", grade.name());
            assert_eq!(joint.typed(Param::BoltGrade, grade.code()).unwrap().get(Param::BoltGrade), grade.code());
        }
        // a preloaded set is made from M12 to M36, not in every size, and not as an anchor
        let hv = joint.typed(Param::BoltGrade, crate::bolt::Grade::Hv.code()).unwrap();
        assert!(hv.typed(Param::Bolt, 24.0).is_some() && hv.typed(Param::Bolt, 10.0).is_none() && hv.typed(Param::Bolt, 18.0).is_none());
        assert!(joint.typed(Param::Bolt, 10.0).unwrap().typed(Param::BoltGrade, crate::bolt::Grade::Hv.code()).is_none());
        assert!(foot.typed(Param::BoltGrade, crate::bolt::Grade::Hv.code()).is_none());
        assert!(joint.typed(Param::BoltGrade, 7.0).is_none() && joint.typed(Param::BoltGrade, 0.5).is_none());
        assert!(joint.params().contains(&Param::BoltGrade) && !Joint::new(Form::Screws, Place::BeamToBeam, 2, Material::Timber).params().contains(&Param::BoltGrade));
        assert!(joint.typed(Param::Rows, 2.5).is_none() && joint.typed(Param::Thickness, 500.0).is_none() && joint.typed(Param::Weld, -1.0).is_none());
        // read back from a file as it was, the sizes under their keys
        let text = serde_json::to_string(&m24).unwrap();
        assert!(text.contains("\"thickness\":0.015") && !text.contains("haunch"), "{text}");
        assert_eq!(serde_json::from_str::<Joint>(&text).unwrap(), m24);
    }
}
