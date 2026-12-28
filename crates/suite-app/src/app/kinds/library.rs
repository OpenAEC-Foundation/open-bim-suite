//! Data types of the library product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

pub mod base {
use crate::app::kinds::library::standards::Setting;
use bim_library::{DrawingStandard, HatchSet, LinearRole, Role, SystemGroup};
use openaec_ui::Language;

/// The Library product's state: the source and the country shown, what is searched for, the
/// category whose tiles show, and what is looked at of a library that is not the project's.
#[derive(Debug, Clone, Default)]
pub struct LibrariesView {
    pub source: Source,
    pub country: Country,
    /// What is typed in the search field; from two letters on the page shows what is found.
    pub query: String,
    /// The category picked in the tree; `None`: the first the source has.
    pub category: Option<Category>,
    /// The tile picked of a library that is not the project's: the right pane shows it.
    pub looked: Option<Item>,
    /// What the page shows of the category: its tiles, the picked thing in 3D, or the IFCX code.
    pub page: Page,
    /// The 3D view shows its thing with its layers pulled apart.
    pub apart: bool,
    /// The item the picked one of the project is compared with, by its key.
    pub beside: Option<String>,
}

#[derive(Debug, Clone)]
pub enum LibrariesMessage {
    Source(Source),
    /// Show this country's content (and so the country source).
    Country(Country),
    /// Typed in the search field.
    Search(String),
    /// A found kind of drawing or setting: show it in its standard, with its fields.
    Open(Setting),
    /// Show the tiles of this category of the source.
    Category(Category),
    /// Look at something of a library that is not the project's, where it lives: from its page
    /// or from a search.
    Look(Item),
    /// Show the category's things as tiles, the picked one in 3D, or their IFCX code.
    Page(Page),
    /// Pull the layers of the thing in the 3D view apart (`true`), or leave them as they lie.
    Apart(bool),
    /// Put this text on the clipboard: the IFCX code of a thing.
    Copy(String),
    /// Take the types and materials out of the project's library that nothing in the project uses.
    Purge,
    /// Compare the picked item of the project with this one of its kind, or with none.
    Beside(Option<String>),
}

/// Where library content comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Source {
    /// The library every project starts with.
    #[default]
    General,
    /// The content of a country: its drawing standard and its types.
    Country,
    /// The house style of a company.
    Company,
    /// The library of the open project, a library file or a component.
    Project,
}

impl Source {
    pub const ALL: [Source; 4] = [Source::General, Source::Country, Source::Company, Source::Project];

    pub fn label(self, l: Language) -> &'static str {
        match self {
            Source::General => l.text("Algemeen", "General"),
            Source::Country => l.text("Land", "Country"),
            Source::Company => l.text("Bedrijf", "Company"),
            Source::Project => l.text("Project", "Project"),
        }
    }

    /// What it holds, in a line: what its button on the ribbon says.
    pub fn purpose(self, l: Language) -> &'static str {
        match self {
            Source::General => l.text(
                "De algemene bibliotheek: waar elk project mee begint, in elk land en bij elk bedrijf.",
                "The general library: what every project starts with, in any country and at any company.",
            ),
            Source::Country => l.text(
                "De inhoud van een land: de tekennorm met haar arceringen, en de types, profielen en producten die daar gebruikelijk zijn.",
                "The content of a country: its drawing standard with its hatches, and the types, profiles and products that are usual there.",
            ),
            Source::Company => l.text(
                "De huisstijl van een bedrijf: logo, kleuren en lettertypen, het titelblok en de sjablonen van zijn tekeningen, en zijn eigen types.",
                "The house style of a company: logo, colours and fonts, the title block and templates of its drawings, and its own types.",
            ),
            Source::Project => l.text(
                "De bibliotheek van het open project: wat het tabblad Bibliotheek van de Modeller toont. Een bibliotheekbestand of een onderdeel dat je opent, staat hier ook.",
                "The library of the open project: what the Modeller's Library tab lists. A library file or a component you open shows here too.",
            ),
        }
    }

    /// Its command on the ribbon.
    pub fn command(self) -> &'static str {
        match self {
            Source::General => "library.general",
            Source::Country => "library.country",
            Source::Company => "library.company",
            Source::Project => "library.project",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Source::General => "construction.library",
            Source::Country => "draw.coordinate",
            Source::Company => "theme.light",
            Source::Project => "project.folder",
        }
    }
}

/// A country whose content the suite holds: so far, its drawing standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Country {
    #[default]
    Netherlands,
    Germany,
    UnitedKingdom,
    UnitedStates,
}

impl Country {
    pub const ALL: [Country; 4] = [Country::Netherlands, Country::Germany, Country::UnitedKingdom, Country::UnitedStates];

    pub fn label(self, l: Language) -> &'static str {
        match self {
            Country::Netherlands => l.text("Nederland", "Netherlands"),
            Country::Germany => l.text("Duitsland", "Germany"),
            Country::UnitedKingdom => l.text("Verenigd Koninkrijk", "United Kingdom"),
            Country::UnitedStates => l.text("Verenigde Staten", "United States"),
        }
    }

    /// The drawing standard its hatches follow.
    pub fn standard(self) -> DrawingStandard {
        match self {
            Country::Netherlands => DrawingStandard::Nen47,
            Country::Germany => DrawingStandard::Din1356,
            Country::UnitedKingdom => DrawingStandard::Iso128,
            Country::UnitedStates => DrawingStandard::Ansi,
        }
    }

    /// That standard's name, as it is written everywhere.
    pub fn standard_name(self) -> &'static str {
        match self {
            Country::Netherlands => "NEN 47",
            Country::Germany => "DIN 1356",
            Country::UnitedKingdom => "ISO 128 / BS 1192",
            Country::UnitedStates => "ANSI",
        }
    }

    /// Whether the steel table of the suite (European sections) is the one used there.
    pub fn european_steel(self) -> bool {
        matches!(self, Country::Netherlands | Country::Germany)
    }
}

/// A kind of thing a library holds: what the tree lists and the page shows the tiles of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Materials,
    /// Planar elements, by what they are for: walls, floors, roofs, ceilings.
    Planar(Role),
    /// Linear elements, by their role: columns, beams and the others.
    Linear(LinearRole),
    /// The steel table linear elements take their profile from.
    Steel,
    /// Systems, by their group.
    Systems(SystemGroup),
    /// The drawing standard: its kinds of drawing and the settings they pick from.
    Kinds,
    Scales,
    LinePatterns,
    Pens,
    LineStyles,
    TextStyles,
    /// The hatches of a set of the catalogue: the signs of NEN 47, or the suite's coloured ones.
    HatchSet(HatchSet),
    /// What each kind of material is drawn with under the drawing standard a source follows.
    Hatches,
    /// The NL-SfB codes of a library, each with the types that have it.
    Codes,
    /// The drawing sets of a library: the rules by which a drawing of a kind is annotated.
    DrawingSets,
    /// The view templates of a library: what a drawing of a kind shows in a phase.
    ViewTemplates,
    /// The objects of a library, by their group: doors, luminaires, air terminals and the rest.
    Objects(bim_library::object::ObjectGroup),
    /// The connection types of a library, by their family: steel, timber and the rest.
    Connections(bim_library::connection::Family),
    /// The service types of a library, by what they carry: ducts, pipes, cable trays and the rest.
    Services(bim_library::service::Carrier),
    /// The insulation and lining types of a library.
    Covers,
    /// The 2D components of Project Ocondat of one series (its place in the catalogue).
    Components(u8),
    /// Every type of a library at one level of development.
    Lod(bim_library::lod::Lod),
    /// The libraries of the online place, to add to the project.
    Online,
    /// A company's house style.
    Colours,
    Fonts,
    /// The sheet formats of the house style, each with its margins and its title block.
    Sheets,
}

impl Category {
    pub fn label(self, l: Language) -> &'static str {
        match self {
            Category::Materials => l.text("Materialen", "Materials"),
            Category::Planar(role) => crate::app::kinds::library::buildups::role_title(role, l),
            Category::Linear(role) => match role {
                LinearRole::Column => l.text("Kolommen", "Columns"),
                LinearRole::Beam => l.text("Balken", "Beams"),
                LinearRole::Member => l.text("Staven", "Members"),
                LinearRole::Mullion => l.text("Stijlen", "Mullions"),
                LinearRole::Skirting => l.text("Plinten", "Skirtings"),
                LinearRole::Pipe => l.text("Leidingen", "Pipes"),
                LinearRole::Duct => l.text("Kanalen", "Ducts"),
                LinearRole::CableTray => l.text("Kabelgoten", "Cable trays"),
                LinearRole::Pile => l.text("Palen", "Piles"),
            },
            Category::Steel => l.text("Staalprofielen", "Steel profiles"),
            Category::Systems(group) => crate::app::kinds::library::explorer_tab::system_group_label(group, l),
            Category::Kinds => l.text("Tekeningsoorten", "Kinds of drawing"),
            Category::Scales => l.text("Schalen", "Scales"),
            Category::LinePatterns => l.text("Lijnpatronen", "Line patterns"),
            Category::Pens => l.text("Lijndiktes", "Line weights"),
            Category::LineStyles => l.text("Lijnstijlen", "Line styles"),
            Category::TextStyles => l.text("Tekststijlen", "Text styles"),
            Category::HatchSet(set) => set.name(),
            Category::Hatches => l.text("Per materiaalsoort", "By kind of material"),
            Category::Codes => "NL-SfB",
            Category::DrawingSets => l.text("Tekeningsets", "Drawing sets"),
            Category::ViewTemplates => l.text("Tekeningtemplates", "Drawing templates"),
            Category::Objects(group) => group.name(crate::app::kinds::library::explorer_tab::lang(l)),
            Category::Connections(family) => family.name(crate::app::kinds::library::explorer_tab::lang(l)),
            Category::Services(carrier) => carrier.name(crate::app::kinds::library::explorer_tab::lang(l)),
            Category::Covers => l.text("isolatie en bekleding", "insulation and lining"),
            Category::Components(series) => bim_library::component::series().get(usize::from(series)).map_or("", |s| s.title(crate::app::kinds::library::explorer_tab::lang(l))),
            Category::Lod(lod) => lod.name(),
            Category::Online => l.text("Open BIM Library", "Open BIM Library"),
            Category::Colours => l.text("Kleuren", "Colours"),
            Category::Fonts => l.text("Lettertypen", "Fonts"),
            Category::Sheets => l.text("Bladformaten", "Sheet formats"),
        }
    }

    /// Whether it is a part of the drawing standard that is set in the right pane.
    pub fn of_standard(self) -> bool {
        matches!(self, Category::Kinds | Category::Scales | Category::LinePatterns | Category::Pens | Category::LineStyles | Category::TextStyles)
    }

    /// The category a setting of the drawing standard is shown in.
    pub fn of_setting(setting: &Setting) -> Category {
        match setting {
            Setting::Kind(_) => Category::Kinds,
            Setting::LinePattern(_) => Category::LinePatterns,
            Setting::Pen(_) => Category::Pens,
            Setting::LineStyle(_) => Category::LineStyles,
            Setting::TextStyle(_) => Category::TextStyles,
            Setting::Scale(_) => Category::Scales,
        }
    }
}

/// What a search finds, and what a tile of the page is of.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Material(Shelf, String),
    BuildUp(Shelf, String),
    Linear(Shelf, String),
    System(Shelf, String),
    /// A profile of the steel table, by its designation.
    Steel(String),
    /// A kind of drawing or a setting of the drawing standard.
    Setting(Setting),
    /// A hatch of the catalogue, by its key.
    Hatch(String),
    /// A 2D component of Project Ocondat, by its id.
    Component(String),
    /// A thing whose category has a page and a pane of its own for every library (an object, a
    /// connection, a service, a cover, a drawing set, a view template, a code): by its key.
    Kept(Shelf, Category, String),
}

/// What the page shows of a category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    /// Its things as tiles.
    #[default]
    Tiles,
    /// The picked thing in 3D.
    Solid,
    /// Its things as an IFCX file keeps them.
    Code,
}

/// A library something was found in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    General,
    Netherlands,
    Project,
}
}

pub mod explorer_tab {
use bim_library::profile::Series;
use bim_library::{Lang, Role, SystemGroup};
use openaec_ui::Language;
use std::collections::HashSet;

/// The Library tab's state: the groups opened and what is picked.
#[derive(Debug, Clone, Default)]
pub struct LibraryView {
    pub open: HashSet<Group>,
    pub picked: Option<Pick>,
}

#[derive(Debug, Clone)]
pub enum LibraryMessage {
    Toggle(Group),
    Pick(Pick),
    /// Give the selected modelled elements this build-up (its id).
    Assign(String),
    /// Give the selected modelled systems this system type (its id).
    AssignSystem(String),
    Import,
    /// Add the types of the Dutch library to the project's: those of the INB template, the
    /// materials beside them and the usual layered build-ups.
    AddInb,
    /// The name and bytes of the library file picked.
    Imported(Option<(String, Vec<u8>)>),
    Export,
    /// Save one drawing set or view template of the project as a library file of its own: what
    /// an office gives back to the library it took it from.
    ExportPart(Part),
    /// The file written, or why not; `None` when the dialog was cancelled.
    Exported(Option<Result<String, String>>),
    /// Save the prices of the project's library as a catalogue of articles for an estimate.
    ExportPrices,
    /// What was written, or why not; `None` when the dialog was cancelled.
    PricesExported(Option<Result<String, String>>),
}

/// One item of the project's library, by its key, that is given back alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    DrawingSet(String),
    ViewTemplate(String),
}

/// A group of the Library tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Materials,
    BuildUps(Role),
    Systems,
    SystemGroup(SystemGroup),
    Linear,
    Steel,
    Series(Series),
}

/// What is picked in the Library tab, shown with its drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Material(String),
    BuildUp(String),
    /// A system type, by id.
    System(String),
    Linear(String),
    /// A profile of the steel table, by designation.
    Steel(String),
}

pub fn system_group_label(group: SystemGroup, l: Language) -> &'static str {
    match group {
        SystemGroup::CurtainWall => l.text("Vliesgevels", "Curtain walls"),
        SystemGroup::Frame => l.text("Kozijnen", "Frames"),
        SystemGroup::TimberFrame => l.text("Houtskeletbouw", "Timber frames"),
        SystemGroup::MetalStud => l.text("Metal stud", "Metal stud walls"),
        SystemGroup::SteelFrame => l.text("Staalframebouw", "Steel frames"),
        SystemGroup::MassTimber => l.text("Massiefhout", "Mass timber"),
        SystemGroup::Masonry => l.text("Metselwerk", "Masonry"),
        SystemGroup::Precast => l.text("Prefab betonwanden", "Precast walls"),
        SystemGroup::SandwichPanel => l.text("Sandwichpanelen", "Sandwich panels"),
        SystemGroup::Cladding => l.text("Gevelbekleding", "Cladding"),
        SystemGroup::Floor => l.text("Vloeren", "Floors"),
        SystemGroup::Roof => l.text("Daken", "Roofs"),
        SystemGroup::Ceiling => l.text("Plafonds", "Ceilings"),
    }
}

/// The library's language for an interface language.
pub fn lang(l: Language) -> Lang {
    match l {
        Language::Dutch => Lang::Nl,
        Language::English => Lang::En,
        Language::German => Lang::De,
        Language::French => Lang::Fr,
        // the library has no texts in the other languages: English
        _ => Lang::En,
    }
}
}

pub mod standards {
use bim_library::drawing::Line;
use bim_library::Lang;

/// What is picked of the standard, what is being typed, and why the last change was refused.
#[derive(Debug, Clone, Default)]
pub struct StandardView {
    pub picked: Option<Setting>,
    pub draft: Option<(Field, String, Lang)>,
    pub refused: Option<String>,
    /// What is typed as a scale to add.
    pub scale: String,
    /// What came of the last file of linetypes: how many patterns were read, or its name.
    pub lin: Option<String>,
}

#[derive(Debug, Clone)]
pub enum StandardMessage {
    Pick(Setting),
    /// Typed into a field of the picked setting, in the language its name is shown in.
    Typed(Field, String, Lang),
    /// Enter in a field: what was typed is taken.
    Done,
    /// Picked from a list for a field.
    Set(Field, String),
    /// A scale the picked kind is drawn at, on or off.
    Scale(u32),
    Hatched(bool),
    AddKind,
    /// A line pattern, a pen, a line style or a text style more, to be set after.
    Add(Part),
    /// Reads a file of AutoCAD linetypes (`.lin`) into the line patterns.
    OpenLin,
    /// The text of the file picked; none when none was.
    LinRead(Option<Result<String, String>>),
    /// Writes the line patterns as a file of AutoCAD linetypes.
    SaveLin,
    /// The name of the file written; none when none was.
    LinSaved(Option<Result<String, String>>),
    /// Typed as a scale to add: "1:25".
    ScaleTyped(String),
    /// Enter in the field of a scale to add.
    AddScale,
    /// What is picked leaves the standard, unless a kind of drawing still uses it.
    Remove,
}

/// A part of the standard that can be picked and set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Kind(String),
    LinePattern(String),
    Pen(String),
    /// A line style: a pen, a line pattern and a colour under a name.
    LineStyle(String),
    TextStyle(String),
    /// A scale, as 1 to this.
    Scale(u32),
}

/// A field of a picked setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Code,
    Number,
    Discipline,
    View,
    /// The usual scale.
    Scale,
    Cut,
    Beyond,
    Hidden,
    Text,
    Width,
    Height,
    Dashes,
    /// A pen's widths at scales: "100=0.35 200=0.25".
    Scaled,
    /// The pen of a line style.
    Pen,
    /// The line pattern of a line style.
    Pattern,
    /// The colour of a line style: "#rrggbb", or nothing.
    Colour,
    /// The line style a kind of drawing draws a line in; nothing: by the kind's pens.
    Line(Line),
}

impl Field {
    /// Whether what is typed is taken at once; a number waits for Enter, half typed it is none.
    pub fn live(self) -> bool {
        matches!(self, Field::Name | Field::Code | Field::Number)
    }
}

/// A kind of setting one more can be added of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    LinePattern,
    Pen,
    LineStyle,
    TextStyle,
}
}

pub mod buildups {
use bim_library::Role;
use openaec_ui::Language;
use crate::app::kinds::library::base::Shelf;

/// Which role's build-ups show, which one is edited, what is being typed as a thickness, and why
/// the last change was refused.
#[derive(Debug, Clone, Default)]
pub struct BuildUpView {
    pub role: Option<Role>,
    pub picked: Option<String>,
    pub draft: Option<(usize, String)>,
    pub refused: Option<String>,
}

impl BuildUpView {
    /// The role whose build-ups show: walls until another is opened.
    pub fn shown(&self) -> Role {
        self.role.unwrap_or(Role::Wall)
    }
}

#[derive(Debug, Clone)]
pub enum BuildUpMessage {
    /// Show the build-ups of this role on the Project page.
    Open(Role),
    /// Edit this build-up of the project.
    Pick(String),
    /// A build-up more of the role shown, of one layer to start with.
    Add,
    /// A copy of the picked one, to change.
    Duplicate,
    Remove,
    /// A name of its own, in place of the rule's; empty for the rule's.
    Named(String),
    /// An NL-SfB code of its own, one of the library's; none for the rule's.
    Coded(Option<String>),
    /// Whether it bears, said by itself; none: as its code says.
    Bearing(Option<bool>),
    /// Whether it is external, said by itself; none: as its code says.
    External(Option<bool>),
    /// Typed as its fire rating; empty for none.
    FireRating(String),
    /// The material (its key) of a layer.
    Material(usize, String),
    /// Typed as a layer's thickness in millimetres.
    Typed(usize, String),
    /// Enter: the typed thickness is taken.
    Done,
    /// A layer more after this one, like it.
    AddLayer(usize),
    RemoveLayer(usize),
    /// Moves a layer towards the exterior or the top (`true`), or away from it.
    Move(usize, bool),
    /// Edit a build-up of another library as a copy in the project.
    Copy(Shelf, String),
    /// Make the elements of the picked build-up as it is now.
    Follow,
}

pub fn role_title(role: Role, l: Language) -> &'static str {
    match role {
        Role::Wall => l.text("Wanden", "Walls"),
        Role::Floor => l.text("Vloeren", "Floors"),
        Role::Roof => l.text("Daken", "Roofs"),
        Role::Ceiling => l.text("Plafonds", "Ceilings"),
    }
}
}

pub mod materials {
use crate::app::kinds::library::base::Shelf;
use bim_library::{Below, HatchKind, Lang};

/// Which material is edited, what is being typed, and how many types held a removal back.
#[derive(Debug, Clone, Default)]
pub struct MaterialView {
    pub picked: Option<String>,
    /// A name as it is being typed, in its language: a name cannot be empty, its field can.
    pub name: Option<(Lang, String)>,
    /// A colour as it is being typed.
    pub hex: Option<String>,
    /// How many types are made of the material a removal was asked of.
    pub in_use: Option<usize>,
    /// The scale its hatch is drawn from, as it is being typed.
    pub from: Option<String>,
    /// A part of its own lines, as it is being typed.
    pub lines: Option<(HatchSide, LineField, String)>,
    /// The name of the chosen hatch standard, as it is being typed.
    pub standard: Option<String>,
    /// Its physics as they are being typed, and why they are not taken yet.
    pub props: Option<[String; 7]>,
    pub props_refused: Option<String>,
    /// Its price as it is being typed, with its unit and whether it is verified, and why it is
    /// not taken yet.
    pub price: Option<([String; 11], bim_library::cost::Unit, bool)>,
    pub price_refused: Option<String>,
    /// Its maker's data as they are being typed, and why they are not taken yet.
    pub maker: Option<[String; 6]>,
    pub maker_refused: Option<String>,
}

/// What of a material a hatch is of: a cut through it, or a face of it that is seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HatchSide {
    Cut,
    Face,
}

/// A part of the own lines of a material's hatch that is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineField {
    /// The colour behind the lines ("#f0e6d2"), of a cut alone.
    Fill,
    Colour,
    /// Degrees, anticlockwise from the horizontal.
    Angle,
    /// Millimetres on the model, from a line (or a pair) to the next.
    Spacing,
    /// Millimetres between the two lines of a pair; empty: single lines.
    Pair,
}

#[derive(Debug, Clone)]
pub enum MaterialMessage {
    /// Under the chosen standard: lines of its own in place of a hatch of the catalogue.
    OwnLines(HatchSide),
    /// Typed as a part of those lines.
    Lines(HatchSide, LineField, String),
    /// Whether those lines are crossed.
    Crossed(HatchSide, bool),
    /// Typed as a part of its maker's data, or as where they are from.
    MakerData(MakerProp, String),
    /// The level of detail the project's drawings show its materials at.
    Detail(bim_library::detail::Detail),
    /// Typed as a part of its price, or as where the price is from.
    Priced(Price, String),
    /// The unit its price is per.
    PriceUnit(bim_library::cost::Unit),
    /// Whether its price was checked against its source.
    PriceVerified(bool),
    /// Take its price away.
    PriceRemove,
    /// Typed as a property of its physics, or as their source or their date.
    Property(Prop, String),
    /// Edit this material of the project.
    Pick(String),
    /// A material more, to be named.
    Add,
    Duplicate,
    Remove,
    /// Typed as its name in a language.
    Named(Lang, String),
    /// Typed as its colour: "#b9b9b9".
    Hex(String),
    /// Its red, green or blue (0, 1, 2) set.
    Channel(usize, u8),
    /// A slider is let go: the model takes the colour.
    Shown,
    Hatch(HatchKind),
    /// Typed as its grade or strength class ("C24"); empty for none.
    Graded(String),
    /// It names this exposure class of concrete ("XC4"), or names it no more.
    Exposed(String, bool),
    /// Its own hatch of the hatch catalogue, by its key; none: drawn by its hatch kind.
    Sign(Option<String>),
    /// Edit a material of another library: a copy of it in the project, under its key.
    Copy(Shelf, String),
    /// The hatch standard the project hatches by, by its key.
    Standard(String),
    /// A standard more: a copy of the chosen one, to be named, and chosen.
    AddStandard,
    /// Typed as the name of the chosen standard.
    StandardNamed(String),
    /// Under the chosen standard: the hatch of a cut through the material, by its key; none:
    /// by its hatch kind.
    Cut(Option<String>),
    /// Under the chosen standard: the hatch of a face of it that is seen; none: no hatch.
    Face(Option<String>),
    /// Typed as the scale from which its hatch is drawn ("100" for 1 : 100); empty: always.
    From(String),
    /// What a smaller drawing shows.
    Below(Below),
    /// Under the chosen standard it names no hatch of its own any more: its sign gives it.
    Usual,
}

/// A field of the price of the picked material that is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Price {
    Currency,
    Material,
    Labour,
    Equipment,
    Subcontractor,
    Other,
    IndexName,
    IndexValue,
    Source,
    Date,
    Region,
}

impl Price {
    pub const ALL: [Price; 11] = [Price::Currency, Price::Material, Price::Labour, Price::Equipment, Price::Subcontractor, Price::Other, Price::IndexName, Price::IndexValue, Price::Source, Price::Date, Price::Region];

    pub fn at(self) -> usize {
        Price::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// A property of the picked material that is typed: its physics, and where they are from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Prop {
    Density,
    Conductivity,
    SpecificHeat,
    Vapour,
    Fire,
    Source,
    Date,
}

/// A part of a material's maker data that is typed into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MakerProp {
    Name,
    Article,
    Gtin,
    Link,
    Source,
    Date,
}

impl MakerProp {
    pub const ALL: [MakerProp; 6] = [MakerProp::Name, MakerProp::Article, MakerProp::Gtin, MakerProp::Link, MakerProp::Source, MakerProp::Date];

    pub fn at(self) -> usize {
        MakerProp::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

impl Prop {
    pub const ALL: [Prop; 7] = [Prop::Density, Prop::Conductivity, Prop::SpecificHeat, Prop::Vapour, Prop::Fire, Prop::Source, Prop::Date];

    pub fn at(self) -> usize {
        Prop::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}
}

pub mod codes {
use bim_library::Lang;

/// Which code is edited, what is being typed as the code, and why the last change was refused.
#[derive(Debug, Clone, Default)]
pub struct CodeView {
    pub picked: Option<String>,
    pub draft: Option<String>,
    pub refused: Option<String>,
    /// How many types have the code a removal was asked of.
    pub in_use: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum CodeMessage {
    /// Edit this code of the project.
    Pick(String),
    /// A code more: under the picked one, else under the external walls.
    Add,
    Remove,
    /// Typed as the code itself.
    Typed(String),
    /// Enter: the typed code is taken, and its types with it.
    Done,
    /// Typed as its name in a language.
    Named(Lang, String),
}
}

pub mod objects {
use crate::app::kinds::library::base::Shelf;
use bim_library::lod::Lod;
use bim_library::object::{ObjectGroup, Side};
use bim_library::{Lang, LinearRole};

/// Which object the right pane shows, why the last change was refused, and what is typed in a
/// field that does not hold together yet.
#[derive(Debug, Clone, Default)]
pub struct ObjectView {
    pub picked: Option<String>,
    /// The side the 2D component is chosen for; none: a floor plan.
    pub plan_face: Option<bim_library::object::Face>,
    /// The level of detail it is chosen for; none: every level.
    pub plan_level: Option<bim_library::detail::Detail>,
    pub refused: Option<String>,
    pub draft: Option<(Field, String)>,
}

#[derive(Debug, Clone)]
pub enum ObjectMessage {
    /// Show this object of the source shown.
    Pick(String),
    /// Take this object of another library into the project's.
    Take(Shelf, String),
    /// Remove the picked object from the project's library.
    Remove,
    /// A generic object more in this group of the project's library.
    Add(ObjectGroup),
    /// A copy of the picked object of the project.
    Copy,
    /// Typed into a field of the picked object of the project.
    Typed(Field, String),
    Level(Lod),
    /// Its own NL-SfB code, or its group's (none).
    Coded(Option<String>),
    /// Whether it is external, said by itself; none: as its code says.
    External(Option<bool>),
    /// Typed as its fire rating; empty for none.
    FireRating(String),
    /// (Not asked of an object: nothing changes.)
    Bearing(Option<bool>),
    /// The material it is of, or none.
    Made(Option<String>),
    /// The 2D component a floor plan draws it by, or its own geometry (none).
    Pictured(Option<String>),
    /// The level of detail that component is chosen for from here on; none: every level.
    PlanLevel(Option<bim_library::detail::Detail>),
    /// The side it is chosen for from here on; none: a floor plan.
    PlanFace(Option<bim_library::object::Face>),
    /// A property more, to be named.
    AddProperty,
    RemoveProperty(usize),
    /// A connector for the building services more.
    AddConnector,
    RemoveConnector(usize),
    /// The side the connector at this place is on.
    ConnectorSide(usize, Side),
    /// The kind of run it takes.
    ConnectorRole(usize, LinearRole),
    /// The service it is of, or that of its object (none).
    ConnectorService(usize, Option<bim_core::Service>),
    /// The elements of the picked object type are made as it is now.
    Follow,
}

/// A field of an object that is typed into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name(Lang),
    /// Its width (0), depth (1) or height (2), in millimetres.
    Size(usize),
    /// How high its underside is above the floor, in millimetres.
    Base,
    /// The most that may go through it (m³/h), and the most pressure it gives (Pa).
    Flow,
    Pressure,
    Predefined,
    /// The name of its property at this place.
    Property(usize),
    /// The value of its property at this place.
    Value(usize),
    /// Of its connector at this place: where it is on its side (0, 1) or its diameter (2), in
    /// millimetres.
    Connector(usize, usize),
}

/// A level to pick: "LOD 300".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level(pub Lod);

impl std::fmt::Display for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.name())
    }
}

/// A material to pick for an object, or none.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub key: Option<String>,
    pub label: String,
}

impl std::fmt::Display for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}
}

pub mod connections {
use crate::app::kinds::library::base::Shelf;

/// Which type the right pane shows, why the last change was refused, and what is typed in a
/// field that does not hold together yet.
#[derive(Debug, Clone, Default)]
pub struct ConnectionView {
    pub picked: Option<String>,
    pub refused: Option<String>,
    pub draft: Option<(Field, String)>,
    /// The types last given to a join, the latest first (five at most).
    pub recent: Vec<String>,
    /// What is typed to find a type for the selected join.
    pub find: String,
}

/// Where the types last given to a join are kept on this machine: beside the preferences.
#[cfg(not(target_arch = "wasm32"))]
fn recent_file() -> Option<std::path::PathBuf> {
    // a test starts as a first run: it does not take over what the person did on this machine
    if crate::testing::active() {
        return None;
    }
    Some(crate::ui::host_io::settings_dir()?.join("connections-used.txt"))
}

/// The keys in a file of the last used types: one a line, five at most, each once.
pub fn recent_in(text: &str) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for key in text.lines().map(str::trim).filter(|key| !key.is_empty()) {
        if keys.len() < 5 && !keys.iter().any(|k| k == key) {
            keys.push(key.to_string());
        }
    }
    keys
}

/// The types last given to a join on this machine, the latest first.
pub fn kept_recent() -> Vec<String> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(text) = recent_file().and_then(|file| std::fs::read_to_string(file).ok()) {
        return recent_in(&text);
    }
    Vec::new()
}

/// Keeps the types last given to a join on this machine. That it cannot is no matter to the
/// join that was given its type: the next start lists none.
pub fn keep_recent(recent: &[String]) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(file) = recent_file() {
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(file, recent.join("\n"));
    }
    let _ = recent;
}

#[derive(Debug, Clone)]
pub enum ConnectionMessage {
    /// The joins of the picked type that are not as it is now are made so.
    Follow,
    /// Show this type of the source shown.
    Pick(String),
    /// Take this type of another library into the project's.
    Take(Shelf, String),
    /// A copy of the picked type of the project, under a key of its own.
    Copy,
    /// Remove the picked type from the project's library.
    Remove,
    /// Typed into a size of the picked type of the project.
    Typed(Field, String),
    /// Make the picked type of the project a favourite, or no longer one.
    Favourite,
    /// Whether the picked line join lets the two go into each other core to core.
    CoreToCore,
    /// The outer layer goes round the end of the wall that runs through, or no longer.
    Wrapped,
    /// An NL-SfB code of its own, one of the library's; none for its family's.
    Coded(Option<String>),
    /// What the plates and bolts of the picked type are of, by its key; none: not said.
    Made(Option<String>),
    /// Typed to find a type for the selected join.
    Find(String),
    /// One more step for the picked type of the project, or one less.
    AddStep(bim_library::steps::Step),
    RemoveStep(usize),
    /// What is done with the body of a step, and which way it runs.
    StepAct(usize, bim_library::steps::Act),
    StepAlong(usize, bim_library::steps::Along),
    /// The steps after this one are for that member, counted from 1; for each at 0.
    StepFor(usize, u8),
}

/// A size of a step that is typed into: a place or a size out (0), across (1) or up (2), as
/// `bim_library::steps::Size` is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepField {
    /// How far before the face the member that stops ends.
    Gap,
    At(usize),
    Size(usize),
    Diameter,
    Hole,
    /// Of a weld.
    Throat,
    /// How long a rod is, or how much a bolt holds.
    Length,
    /// How often it comes back, and how far apart.
    Count,
    By(usize),
}

/// A size of a plate that is typed into, or the name of its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// A name of its own, in place of the rule's (empty: the rule's again).
    Name,
    Thickness,
    /// An end plate's margin past the profile; a fin plate's edge distance.
    Margin,
    /// A fin plate's gap to the face; how far apart a line join keeps its elements (empty: it
    /// says nothing of it).
    Gap,
    /// How far from the joint a line join's bevel cuts the mitre off (empty: as the kernel does).
    Bevel,
    /// How deep a line join lets the one that stops into the other, and the width (0) and the height
    /// (1) of the profile along their edge (empty: it says nothing of it).
    Rebate,
    Post(usize),
    Bolt,
    Hole,
    Rows,
    /// A base plate's bed of grout.
    Grout,
    /// A base plate's anchors, a tee's branch or a transition's length.
    Length,
    /// A bend's radius, as a multiple of the profile.
    Radius,
    /// A joint's rotational stiffness in kNm/rad, where it is known.
    Stiffness,
    /// What a fitting of a service loses, and the number it is ordered by, where they are known.
    LossFactor,
    Article,
    /// A size of a connector.
    Size(bim_library::joint::Param),
    /// A size of a step of a type made of steps.
    Step(usize, StepField),
}
}

pub mod services {
use crate::app::kinds::library::base::Shelf;
use bim_library::service::{BendStyle, Joint, TeeStyle, TransitionStyle};
use bim_library::Lang;

/// Which service type and which cover type the right pane shows, why the last change was
/// refused, and what is typed in a field that does not hold together yet.
#[derive(Debug, Clone, Default)]
pub struct ServiceView {
    pub picked: Option<String>,
    pub cover: Option<String>,
    pub refused: Option<String>,
    pub draft: Option<(Field, String)>,
}

#[derive(Debug, Clone)]
pub enum ServiceMessage {
    /// Show this service type of the source shown.
    Pick(String),
    /// Show this cover type of the source shown.
    PickCover(String),
    /// Take this service type of another library into the project's.
    Take(Shelf, String),
    /// Take this cover type of another library into the project's.
    TakeCover(Shelf, String),
    /// Make the elements of the picked type as the type is now.
    Follow,
    /// A copy of the picked type of the project, under a key of its own.
    Copy,
    /// Remove the picked type from the project's library.
    Remove,
    /// Typed into a field of the picked type of the project.
    Typed(Field, String),
    /// One more size after the last of the picked type.
    AddSize,
    RemoveSize(usize),
    Bend(BendStyle),
    Tee(TeeStyle),
    Transition(TransitionStyle),
    Joint(Joint),
    /// The size with this nominal size of a type of this shelf, into the project as a linear
    /// type, named in this language.
    Run(Shelf, String, String, Lang),
}

/// What is typed into, of the picked type of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name(Lang),
    /// The nominal size of a size, by its place in the series.
    Nominal(usize),
    Width(usize),
    Height(usize),
    Wall(usize),
    /// The radius of a bend, in sizes.
    Radius,
    /// The length it is sold in; nothing typed: none.
    Length,
    /// The thickness of the picked cover type.
    Cover,
    /// The name of its own of the picked cover type (empty: the rule's again).
    CoverName,
}
}

pub mod online {
use bim_library::remote::Index;

/// The place, its index once fetched, which library is picked, whether something is being
/// fetched, and what was last said: how many things were added, or why not.
#[derive(Debug, Clone)]
pub struct OnlineView {
    pub place: String,
    pub index: Option<Index>,
    pub picked: Option<String>,
    pub busy: bool,
    pub added: Option<(String, usize)>,
    pub failed: Option<String>,
}

impl Default for OnlineView {
    fn default() -> Self {
        Self { place: PLACE.into(), index: None, picked: None, busy: false, added: None, failed: None }
    }
}

#[derive(Debug, Clone)]
pub enum OnlineMessage {
    /// Fetch the index of the place.
    Refresh,
    /// The index came back, or why it did not.
    Index(Result<String, String>),
    /// Show this library of the index.
    Pick(String),
    /// Fetch this library and add it to the project's.
    Take(String),
    /// A library came back, or why it did not.
    Library(String, Result<String, String>),
}

/// Where the suite's own online libraries are kept: the address of the index's folder.
pub const PLACE: &str = "https://raw.githubusercontent.com/octaafpc/open-bim-library/main/";
}

pub mod drawing_sets {
use bim_library::annotate::{Frame, Gives, Place};

/// Which drawing set the right pane shows.
#[derive(Debug, Clone, Default)]
pub struct DrawingSetView {
    pub picked: Option<String>,
    /// What is being typed in a field, as it is typed (a comma at its end stays).
    pub typing: Option<(Field, String)>,
}

#[derive(Debug, Clone)]
pub enum DrawingSetMessage {
    /// Show this drawing set of the source shown.
    Pick(String),
    /// Take this set of the library shown into the project as a copy, and show it there.
    Copy(String),
    /// A set of no rules yet more in the project, for the kind of drawing of the picked one.
    New,
    /// The kind of drawing (its key) the picked set is for.
    Kind(String),
    /// Take the picked set of the project away.
    Remove,
    Typed(Field, String),
    /// Move a rule (its key) one place up, or down.
    Move(String, bool),
    RuleRemove(String),
    RuleAdd,
    /// A label type more, and one (its key) that no rule gives taken away.
    LabelAdd,
    LabelRemove(String),
    Gives(String, GivesChoice),
    /// Turn a rule (its key) on or off.
    RuleOn(String, bool),
    /// The frame, the place, the text style (its key) and the leader of a label type (its key).
    LabelFrame(String, Frame),
    LabelPlace(String, Place),
    LabelStyle(String, String),
    LabelLeader(String, bool),
}

/// A field of the picked set that is typed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Field {
    Name,
    Scale,
    /// The IFC classes a rule (its key) takes.
    Classes(String),
    /// The NL-SfB codes a rule (its key) takes.
    Codes(String),
    /// The fields a label type (its key) reads, as words.
    Fields(String),
    /// What the name of the type of a rule's elements has in it, and the property they have.
    TypePart(String),
    Property(String),
    RuleName(String),
    LabelName(String),
    /// What stands between two fields of a label type.
    Separator(String),
}

/// What a rule gives, as it is picked: a label of the set or a dimension.
#[derive(Debug, Clone, PartialEq)]
pub struct GivesChoice {
    pub gives: Gives,
    pub label: String,
}

impl std::fmt::Display for GivesChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}
}

pub mod view_templates {
use bim_library::template::{Detail, Phase};

/// Which view template the right pane shows.
#[derive(Debug, Clone, Default)]
pub struct ViewTemplateView {
    pub picked: Option<String>,
    /// What is being typed in a field, as it is typed.
    pub typing: Option<(Field, String)>,
    /// The classes of a rule (its key) as they are being typed (a comma at the end stays).
    pub classes: Option<(String, String)>,
    /// The colour of a rule (its key) as it is being typed.
    pub colour: Option<(String, String)>,
    /// The property of a rule (its key) as it is being typed.
    pub property: Option<(String, String)>,
}

/// Which pen of a look: the one of what is cut, or of what is seen beyond.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenSlot {
    Cut,
    Beyond,
}

#[derive(Debug, Clone)]
pub enum ViewTemplateMessage {
    /// The pen (a key of the drawing standard, or none) of a rule (its key) for what is cut or seen.
    Pen(String, PenSlot, Option<String>),
    /// Typed as the colour of a rule (its key): "#b9b9b9"; empty for none.
    Colour(String, String),
    /// Show this view template of the source shown.
    Pick(String),
    /// Take this template of the library shown into the project as a copy, and show it there.
    Copy(String),
    /// Take the picked template of the project away.
    Remove,
    Typed(Field, String),
    Phase(Phase),
    /// The template (its key) the picked one builds on, or none.
    On(Option<String>),
    Set(Flag, bool),
    /// The drawing set that annotates it (its key), or none.
    DrawingSet(Option<String>),
    /// The detail of a rule (its key), or of what no rule takes; none: as its scale gives.
    Detail(Option<String>, Option<Detail>),
    /// Move a rule (its key) one place up, or down.
    Move(String, bool),
    RuleRemove(String),
    /// A rule more, tried last.
    RuleAdd,
    /// Typed as the IFC classes a rule (its key) takes, between commas.
    Classes(String, String),
    /// Typed as the property a rule (its key) asks of them: "Diameter = 16"; empty for none.
    Property(String, String),
}

/// A field of the picked template that is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Name,
    Scale,
    /// What stands on the sheet of a piece, in rows; empty: it makes no sheet.
    Sheet,
    /// What the QR code on that sheet opens.
    Address,
}

/// Something of the picked template that is on or off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Flag {
    Dimensions,
    Levels,
    /// Views made new of its kind of drawing follow it.
    ForNew,
    /// Whether what no rule takes is hatched where it is cut.
    Hatched,
    /// Of the sheet of a piece: measured in chains, the bars labelled, what is cast in labelled.
    Chains,
    LabelBars,
    LabelCastIn,
    /// Whether the elements of a rule (its key) show.
    Shown(String),
    /// Whether the elements of a rule (its key) are drawn faint.
    Faint(String),
}
}

pub mod house {
use bim_library::house::{Field, HouseStyle, Terminator};
use bim_library::Lang;

/// Which colour is set, which sheet format the sample shows, what is being typed that was not
/// taken, and why not.
#[derive(Debug, Clone, Default)]
pub struct HouseView {
    pub colour: Option<String>,
    pub sheet: Option<String>,
    /// The row of the title block its fields show, counted from the top.
    pub row: usize,
    pub draft: Option<(Typed, String)>,
    pub refused: Option<String>,
    /// What the last `brand.yaml` did: how many things were taken from one, or where one was
    /// saved.
    pub brand: Option<String>,
    /// The house style file last saved or opened, by its name.
    pub file: Option<String>,
}

/// Where the house styles kept on this machine are: beside the preferences.
#[cfg(not(target_arch = "wasm32"))]
fn kept_file() -> Option<std::path::PathBuf> {
    // a test starts as a first run: it does not take over what the person kept on this machine
    if crate::testing::active() {
        return None;
    }
    Some(crate::ui::host_io::settings_dir()?.join("house-styles.ifcx"))
}

/// The house styles kept on this machine; one that no longer reads is left out with the rest.
pub fn kept_styles() -> Vec<HouseStyle> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(value) = kept_file().and_then(|file| std::fs::read(file).ok()).and_then(|bytes| serde_json::from_slice(&bytes).ok()) {
        return bim_library::house::read(&value).unwrap_or_default();
    }
    Vec::new()
}

/// The house style a project starts with, until a file brings its own: the one kept last on this
/// machine, else the suite's.
pub fn first_style(mut kept: Vec<HouseStyle>) -> HouseStyle {
    kept.pop().unwrap_or_else(HouseStyle::starter)
}

/// Keeps `styles` on this machine, for every project; a new one starts with the last.
pub fn keep_styles(styles: &[HouseStyle]) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(file) = kept_file() {
        let data: Vec<serde_json::Value> = styles.iter().map(bim_library::house::node).collect();
        let whole = serde_json::json!({"header": {"id": "house-styles", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "", "timestamp": ""}, "imports": [bim_library::schema::import()], "schemas": {}, "data": data});
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|why| why.to_string())?;
        }
        return std::fs::write(file, whole.to_string()).map_err(|why| why.to_string());
    }
    let _ = styles;
    Ok(())
}

#[derive(Debug, Clone)]
pub enum HouseMessage {
    /// The project takes this house style whole, by its key.
    Style(String),
    /// The sheets have the drawing frame of this house style.
    Frame(String),
    /// Keep the project's house style on this machine, to choose in any project.
    Keep,
    /// Set this colour, by its key.
    Colour(String),
    /// A colour more, of the office's own.
    AddColour,
    /// Removes the colour picked, when it is one of the office's own.
    RemoveColour,
    /// Show this sheet format as the sample.
    Sheet(String),
    Typed(Typed, String, Lang),
    Terminator(Terminator),
    /// The drawings of the project write their dimensions as the house style says.
    UseDimensions,
    /// The hatch standard the office hatches by (its key); none: the library's own choice.
    HatchStandard(Option<String>),
    /// Pick a picture for the logo.
    OpenLogo,
    /// The bytes of the picture picked; none: nothing was picked.
    LogoRead(Option<Vec<u8>>),
    RemoveLogo,
    RemoveLetterhead,
    /// Pick a `brand.yaml` of the OpenAEC Blueprint to take the name, the colours and the
    /// typefaces from.
    OpenBrand,
    /// The text of the picked file, or why it could not be read; none: nothing was picked.
    BrandRead(Option<Result<String, String>>),
    /// Pick the folder with a `brand.yaml` every OpenAEC tool on this computer has its style from.
    OpenShared,
    /// The folder picked, for this project too; none: nothing was picked.
    Shared(Option<std::path::PathBuf>),
    /// No OpenAEC tool has an office's style any more; the project keeps what it has.
    LeaveShared,
    /// Save the house style's name, colours and typefaces as a `brand.yaml`.
    SaveBrand,
    /// The name of the file it was saved as, or why not; none: nothing was picked.
    BrandSaved(Option<Result<String, String>>),
    /// Save the whole house style as a file of its own (IFCX), to take to another project.
    SaveFile,
    /// The name of the file it was saved as, or why not; none: nothing was picked.
    FileSaved(Option<Result<String, String>>),
    /// Pick a file with a house style in it, for the project to take over whole.
    OpenFile,
    /// The name and the bytes of the file picked; none: nothing was picked.
    FileRead(Option<(String, Vec<u8>)>),
    /// A sheet format more: a copy of the one the sample shows.
    AddSheet,
    /// Removes the sheet format the sample shows.
    RemoveSheet,
    /// Something of the rows of the title block.
    Block(BlockEdit),
}

/// What is done to the rows of the title block, to the row its fields show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockEdit {
    /// Show this row.
    Row(usize),
    /// A row more, under it.
    AddRow,
    RemoveRow,
    /// One place up, or down.
    MoveRow(bool),
    /// This cell shows this field.
    Field(usize, Field),
    AddCell,
    RemoveCell(usize),
}

/// A field of the house style that is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    Name,
    Address,
    Postcode,
    City,
    Country,
    Phone,
    Email,
    Website,
    Slogan,
    Registration,
    TextFont,
    HeadingFont,
    /// The colour picked, as six hexadecimal digits.
    Hex,
    /// The name of the colour picked, in the interface's language.
    ColourName,
    TextHeight,
    TerminatorSize,
    Gap,
    Overshoot,
    BlockWidth,
    /// The height of a row of the title block.
    RowHeight(usize),
    /// Of a row, how much of its width a cell has.
    CellShare(usize, usize),
    /// The name of the sheet format the sample shows, and its sizes.
    SheetKey,
    SheetWidth,
    SheetHeight,
    /// A margin of it: left, top, right or bottom.
    SheetMargin(usize),
}
}

pub mod sets {
/// What is typed of the property sets of an item (the path of its node) and does not hold together
/// yet, and why the last change was refused.
#[derive(Debug, Clone, Default)]
pub struct SetsView {
    pub draft: Option<(String, Field, String)>,
    pub refused: Option<String>,
}

/// A change of the property sets of an item of the project's library, by the path of its node.
#[derive(Debug, Clone)]
pub enum SetsMessage {
    Typed(String, Field, String),
    /// A set more, of one blank property.
    AddSet(String),
    RemoveSet(String, usize),
    /// A blank property more in the set at this place.
    AddProperty(String, usize),
    RemoveProperty(String, usize, usize),
}

/// What is typed into: of the set at the first place, the property at the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The mark of the type itself, beside its sets (`bim_library::mark`).
    Mark,
    /// The name of the set.
    Set(usize),
    /// The name of its property.
    Property(usize, usize),
    /// The value of its property.
    Value(usize, usize),
}
}

pub mod prices {
use super::materials::Price;
use bim_library::cost::Unit;

/// The price of the type picked in the project as it is being typed, and why it is not taken.
#[derive(Debug, Clone, Default)]
pub struct PriceView {
    /// The type (the path of its node), the fields, the unit and whether it was checked.
    pub draft: Option<(String, [String; 11], Unit, bool)>,
    pub refused: Option<String>,
}

#[derive(Debug, Clone)]
pub enum PriceMessage {
    /// Typed as a part of the price, or as where it is from.
    Typed(Price, String),
    /// The unit it is per.
    Unit(Unit),
    /// Whether it was checked against its source.
    Verified(bool),
    /// Take the price away.
    Remove,
}
}

pub mod profiles {
use crate::app::kinds::library::base::Shelf;
use bim_library::LinearRole;

/// Which role's types show, which one is edited, what is being typed, what of the steel table
/// shows, and why the last change was refused.
#[derive(Debug, Clone, Default)]
pub struct ProfileView {
    pub role: Option<LinearRole>,
    pub picked: Option<String>,
    /// The corner of a free shape that is picked: its ring (the outline first), its place in it.
    pub corner: Option<(usize, usize)>,
    pub draft: Option<(usize, String)>,
    pub find: String,
    pub series: Option<&'static str>,
    pub refused: Option<String>,
}

impl ProfileView {
    /// The role whose types show: columns until another is opened.
    pub fn shown(&self) -> LinearRole {
        self.role.unwrap_or(LinearRole::Column)
    }
}

#[derive(Debug, Clone)]
pub enum ProfileMessage {
    /// Show the types of this role on the Project page.
    Open(LinearRole),
    /// Edit this type of the project.
    Pick(String),
    /// A type more of the role shown, a rectangle to start with.
    Add,
    Duplicate,
    Remove,
    /// A name of its own, in place of the rule's; empty for the rule's.
    Named(String),
    /// An NL-SfB code of its own, one of the library's; none for the rule's.
    Coded(Option<String>),
    /// Whether it bears, said by itself; none: as its code and its role say.
    Bearing(Option<bool>),
    /// Whether it is external, said by itself; none: as its code says.
    External(Option<bool>),
    /// Typed as its fire rating; empty for none.
    FireRating(String),
    /// What a pile of it is drawn with on a pile plan; none: a mark by its size.
    Symbol(Option<bim_library::PileSymbol>),
    /// How a pile of it is made, which names it; none: as its material and its shaft say.
    PileKind(Option<bim_library::PileKind>),
    /// What a member of it does, which names it; none: a member.
    MemberKind(Option<bim_library::MemberKind>),
    Role(LinearRole),
    /// The material, by its key.
    Material(String),
    /// Another of IFC's profile definitions, about the size of the one it had.
    Definition(&'static str),
    /// The profile as a free shape, by its corners.
    Free,
    /// Pick this corner of the free shape: its ring, its place in it.
    PickCorner(usize, usize),
    /// A corner of the free shape goes to `to` (metres); a new one is put in at `at`.
    Corner { ring: usize, at: usize, new: bool, to: [f64; 2] },
    /// The picked corner goes, and an opening with fewer than three with it.
    RemoveCorner,
    /// A square opening more in the free shape.
    AddOpening,
    /// Typed as the value of an attribute of the profile definition.
    Typed(usize, String),
    /// Enter: the typed value is taken.
    Done,
    /// Typed to find a profile of the steel table.
    Find(String),
    /// Show one series of the steel table (by its name in a designation), or all.
    Series(Option<&'static str>),
    /// A profile of the steel table is clicked: the picked type takes it; with none picked, a
    /// type of the role shown is made of it.
    Steel(String),
    /// From a search: a beam of this profile of the steel table, in the project.
    FromSteel(String),
    /// Edit a type of another library as a copy in the project.
    Copy(Shelf, String),
    /// Make the elements of the picked type as it is now.
    Follow,
}
}

pub mod systems {
use crate::app::kinds::library::base::Shelf;
use bim_library::{Corner, Pattern, SystemGroup};

/// Which group's types show, which one is edited, which of its parts shows its fields, what is
/// being typed, and why the last change was refused.
#[derive(Debug, Clone, Default)]
pub struct SystemView {
    pub group: Option<SystemGroup>,
    pub picked: Option<String>,
    pub part: Part,
    pub draft: Option<(Part, Size, String)>,
    pub refused: Option<String>,
}

impl SystemView {
    /// The group whose types show: curtain walls until another is opened.
    pub fn shown(&self) -> SystemGroup {
        self.group.unwrap_or(SystemGroup::CurtainWall)
    }
}

#[derive(Debug, Clone)]
pub enum SystemMessage {
    /// Whether it bears, said by itself; none: as its code and its group say.
    Bearing(Option<bool>),
    /// Whether it is external, said by itself; none: as its code says.
    External(Option<bool>),
    /// Typed as its fire rating; empty for none.
    FireRating(String),
    /// Show the types of this group on the Project page.
    Open(SystemGroup),
    /// Edit this type of the project.
    Pick(String),
    /// A type more of the group shown: the general library's first of that group.
    Add,
    Duplicate,
    Remove,
    /// Another group, and so another IFC class; a floor or a ceiling lies, the others stand.
    Group(SystemGroup),
    Corners(Corner),
    /// An NL-SfB code of its own, one of the library's; none for the rule's.
    Coded(Option<String>),
    /// Show the fields of this part.
    Part(Part),
    /// Typed as a size.
    Typed(Part, Size, String),
    /// Enter: the typed size is taken.
    Done,
    /// The material (its key) of a part's panels.
    PanelMaterial(Part, String),
    /// The material (its key) of a part's members.
    MemberMaterial(Part, String),
    Pattern(Part, Pattern),
    Members(Part, Lie),
    /// How many plates lie at a frame's head (`true`) or its foot.
    Plates(Part, bool, u8),
    /// The top plates of a framed part between its end studs, or over them.
    TopBetween(Part, bool),
    /// A layer more at the exterior (`true`) or the interior, against the outermost there.
    AddLayer(bool),
    RemoveLayer(usize),
    /// Moves a layer towards the exterior (`true`) or the interior.
    Move(usize, bool),
    /// Lays the layers against one another.
    CloseUp,
    /// Edit a type of another library as a copy in the project.
    Copy(Shelf, String),
    /// Make the elements of the picked type as it is now.
    Follow,
}

/// A part of a system type across its face: the face itself, or a layer by its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    #[default]
    Face,
    Layer(usize),
}

/// A size of a type or of one of its parts, typed in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// A grid's bays, centre to centre.
    Bay,
    /// A grid's rows, centre to centre.
    Row,
    /// The panels' thickness.
    Thickness,
    /// The members' size in the face.
    Width,
    /// The members' size across the face.
    Depth,
    /// How high a frame's header over an opening is.
    Header,
    /// How long a frame's prefab units are at most; empty for a frame made in one piece.
    Unit,
    /// A layer's centre from the face, the exterior positive.
    Offset,
    /// How high above its level a lying type lies.
    Lying,
}

/// How a part's members lie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lie {
    /// A layer of boards alone, laid edge to edge.
    None,
    /// On the lines of the grid.
    Grid,
    /// As a frame: plates along its foot and head, studs between them.
    Framed,
}
}
