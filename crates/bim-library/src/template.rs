//! View templates: what a drawing of a kind shows in a phase, and how.
//!
//! A view template is for a kind of drawing of the drawing standard (a floor plan, a section),
//! a design phase and a scale. It says per class of element whether it shows, in what detail,
//! with which pens, hatched or not and in which colour, cut and seen; and which drawing set
//! annotates it ([`crate::annotate`]). The house style says how things look in general (a pen,
//! a text style); a view template says what a drawing of a kind shows and picks from those.
//!
//! - A **rule** is a filter ([`crate::annotate::Filter`]: IFC class, NL-SfB code, type,
//!   property) and a look. The rules are tried in order and the first that takes an element
//!   gives its look; what no rule takes has the template's own look (`otherwise`).
//! - A **look** leaves open what it does not set: the kind of drawing's own pens and hatching
//!   hold there.
//! - The **detail** of an element rises with the scale and the phase: an outline, one hatch for
//!   the whole element, its layers each with their hatch, or all of it with its parts.
//!
//! [`ViewTemplate::look`] says how one element is drawn; it needs no view.
//!
//! **In layers.** A template builds on another (`on`) and says only what is different there:
//! "general", on it "architecture", "structure", "services" and "fabrication", on fabrication
//! "steel", "concrete" and "wood framing", on concrete "prefab concrete", and on those the plans,
//! sections and details. [`layered_look`] draws an element by such a pile: of each question
//! (its pens, its hatching, its detail, whether it shows) the uppermost template that answers it
//! gives the answer. A template without a kind of drawing is for every kind, one of scale 0
//! leaves the view its scale. The program calls them drawing templates.
//!
//! **A sheet.** On the last level a template also says how the drawing of a piece is put together
//! ([`SheetLayout`]): which views stand on its sheet and where, and what is measured and labelled
//! in them. The drawings of an assembly are made from it without a hand: every template that
//! builds on the one for what the piece is made of and has a layout gives one sheet
//! ([`crate::Library::sheet_templates`]), as a formwork and a reinforcement drawing of a concrete
//! hull.
//!
//! In IFCX a view template is a node with its English name and `openaec::viewtemplate` (all of
//! it). A library holds its view templates ([`crate::Library::view_templates`]).

use crate::annotate::{Described, Filter};
use crate::material::Names;
use crate::{uuid, Lang, LibraryError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The attribute of a view template's node.
pub const VIEW_TEMPLATE: &str = "openaec::viewtemplate";

/// The key of the template the sheet of a prefab unit of a framed system is laid out by.
pub const UNIT_SHEET: &str = "fabrication-wood-element";

/// The design phases of a Dutch building project, as the standard task description (DNR-STB)
/// has them, and the permit application between the final and the technical design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// Structuurontwerp (SO).
    Sketch,
    /// Voorontwerp (VO).
    Preliminary,
    /// Definitief ontwerp (DO).
    Final,
    /// The application for the building permit (omgevingsvergunning).
    Permit,
    /// Technisch ontwerp (TO).
    Technical,
    /// Uitvoeringsgereed ontwerp (UO).
    Construction,
}

impl Phase {
    pub const ALL: [Phase; 6] = [Phase::Sketch, Phase::Preliminary, Phase::Final, Phase::Permit, Phase::Technical, Phase::Construction];

    /// Its Dutch abbreviation, as drawings are named and numbered by it.
    pub fn code(self) -> &'static str {
        match self {
            Phase::Sketch => "SO",
            Phase::Preliminary => "VO",
            Phase::Final => "DO",
            Phase::Permit => "OV",
            Phase::Technical => "TO",
            Phase::Construction => "UO",
        }
    }

    /// Its name in Dutch and in English.
    pub fn name(self, lang: Lang) -> &'static str {
        let (nl, en) = match self {
            Phase::Sketch => ("structuurontwerp", "sketch design"),
            Phase::Preliminary => ("voorontwerp", "preliminary design"),
            Phase::Final => ("definitief ontwerp", "final design"),
            Phase::Permit => ("omgevingsvergunning", "building permit"),
            Phase::Technical => ("technisch ontwerp", "technical design"),
            Phase::Construction => ("uitvoeringsgereed ontwerp", "construction design"),
        };
        if lang == Lang::Nl {
            nl
        } else {
            en
        }
    }
}

/// How much of an element a drawing shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    /// Its outline, filled in one tone where it is cut.
    Outline,
    /// One hatch for the whole element, by its main material.
    #[default]
    Coarse,
    /// Its layers, each with its material's hatch.
    Layers,
    /// All of it: its layers and its parts (frames, studs, fixings).
    Full,
}

impl Detail {
    pub const ALL: [Detail; 4] = [Detail::Outline, Detail::Coarse, Detail::Layers, Detail::Full];

    /// The level of detail of the library it asks of an item ([`crate::detail`]): an outline is
    /// LOD 200, one hatch and the layers LOD 350, all of it LOD 500.
    pub fn level(self) -> crate::detail::Detail {
        match self {
            Detail::Outline => crate::detail::Detail::D200,
            Detail::Coarse | Detail::Layers => crate::detail::Detail::D350,
            Detail::Full => crate::detail::Detail::D500,
        }
    }
}

impl crate::BuildUp {
    /// The bands a section through it shows in a drawing of this detail: its outline, one band
    /// of its thickest layer's material, or its layers.
    pub fn drawn(&self, detail: Detail) -> Vec<crate::detail::Band<'_>> {
        match detail {
            Detail::Outline => self.at(crate::detail::Detail::D200),
            Detail::Coarse => {
                let main = self.layers.iter().max_by(|a, b| a.thickness.total_cmp(&b.thickness)).map(|layer| layer.material.as_str());
                vec![crate::detail::Band { thickness: self.thickness(), material: main }]
            }
            Detail::Layers | Detail::Full => self.at(crate::detail::Detail::D350),
        }
    }
}

/// How an element is drawn. What is none is left to the kind of drawing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// Not drawn at all.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Detail>,
    /// The pen (a key of the drawing standard) of what is cut, and of what is seen beyond.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beyond: Option<String>,
    /// Whether what is cut is hatched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hatched: Option<bool>,
    /// A colour of its own for its lines and its fill, in place of its material's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<[u8; 3]>,
    /// Drawn faint (in halftone): what is there already, or of another discipline.
    #[serde(default, skip_serializing_if = "is_false")]
    pub faint: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Look {
    /// Not drawn.
    pub fn hidden() -> Self {
        Self { hidden: true, ..Self::default() }
    }

    /// `self` where it sets something, else `under`.
    pub fn over(&self, under: &Look) -> Look {
        Look {
            hidden: self.hidden || under.hidden,
            detail: self.detail.or(under.detail),
            cut: self.cut.clone().or_else(|| under.cut.clone()),
            beyond: self.beyond.clone().or_else(|| under.beyond.clone()),
            hatched: self.hatched.or(under.hatched),
            colour: self.colour.or(under.colour),
            faint: self.faint || under.faint,
        }
    }
}

/// Something that stands on the sheet of a piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SheetPart {
    /// The plan, cut halfway up.
    Plan,
    /// The section along its length.
    LongSection,
    /// The section across it.
    CrossSection,
    /// The piece from a corner and from above.
    Isometric,
    /// The bending schedule of its bars.
    BarSchedule,
    /// The list of what is cast in.
    CastInSchedule,
    /// Of a prefab unit of a framed system: square on, cut upright, cut level.
    Front,
    Upright,
    Level,
    /// Its timber and boards, how much that is, all the units, and the notes.
    MaterialList,
    Quantities,
    UnitList,
    Notes,
    /// A QR code with what the unit is, or that opens its page.
    Code,
    /// Nothing: what follows in the row stands a column further.
    Empty,
}

impl SheetPart {
    pub const ALL: [SheetPart; 15] = [
        SheetPart::Plan, SheetPart::LongSection, SheetPart::CrossSection, SheetPart::Isometric, SheetPart::BarSchedule, SheetPart::CastInSchedule,
        SheetPart::Front, SheetPart::Upright, SheetPart::Level, SheetPart::MaterialList, SheetPart::Quantities, SheetPart::UnitList, SheetPart::Notes, SheetPart::Code, SheetPart::Empty,
    ];

    /// Its name in Dutch and in English.
    pub fn name(self, lang: Lang) -> &'static str {
        let (nl, en) = match self {
            SheetPart::Plan => ("plattegrond", "plan"),
            SheetPart::LongSection => ("langsdoorsnede", "long section"),
            SheetPart::CrossSection => ("dwarsdoorsnede", "cross section"),
            SheetPart::Isometric => ("isometrie", "isometric view"),
            SheetPart::BarSchedule => ("buigstaat", "bar schedule"),
            SheetPart::CastInSchedule => ("instortstaat", "cast-in schedule"),
            SheetPart::Front => ("vooraanzicht", "front view"),
            SheetPart::Upright => ("verticale doorsnede", "upright section"),
            SheetPart::Level => ("horizontale doorsnede", "level section"),
            SheetPart::MaterialList => ("materiaalstaat", "material list"),
            SheetPart::Quantities => ("hoeveelhedenstaat", "quantities"),
            SheetPart::UnitList => ("elementenoverzicht", "list of elements"),
            SheetPart::Notes => ("renvooi", "notes"),
            SheetPart::Code => ("QR-code", "QR code"),
            SheetPart::Empty => ("leeg", "empty"),
        };
        if lang == Lang::Nl { nl } else { en }
    }

    /// Whether it is a table, else a view of the piece.
    pub fn is_schedule(self) -> bool {
        matches!(self, SheetPart::BarSchedule | SheetPart::CastInSchedule)
    }

    /// Whether only the sheet of a prefab unit has it.
    pub fn of_unit(self) -> bool {
        use SheetPart::*;
        matches!(self, Front | Upright | Level | MaterialList | Quantities | UnitList | Notes | Code)
    }
}

/// How the sheet of a piece is put together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetLayout {
    /// What stands on it: rows from the top down, each from the left to the right. Those under
    /// each other stand in one column.
    pub rows: Vec<Vec<SheetPart>>,
    /// Whether the faces of its elements and what is cast in are measured in chains; else the
    /// whole sizes alone.
    #[serde(default)]
    pub chains: bool,
    /// Whether the plan labels the reinforcement of its elements, and what is cast in.
    #[serde(default)]
    pub label_bars: bool,
    #[serde(default)]
    pub label_cast_in: bool,
    /// What its QR code opens: an address with `{project}`, `{element}` and `{drawing}` in it;
    /// empty: the code says itself what the unit is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
}

impl SheetLayout {
    /// Whether it is the sheet of a prefab unit, not of an assembly.
    pub fn of_unit(&self) -> bool {
        self.rows.iter().flatten().any(|p| p.of_unit())
    }

    /// The parts in words, the rows apart by a slash: "plan, isometric view / long section".
    pub fn text(&self, lang: Lang) -> String {
        self.rows.iter().map(|row| row.iter().map(|part| part.name(lang)).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>().join(" / ")
    }

    /// The rows `text` names, in Dutch or in English; none when it names something else, one part
    /// twice, or nothing.
    pub fn rows_of(text: &str) -> Option<Vec<Vec<SheetPart>>> {
        let part = |word: &str| SheetPart::ALL.into_iter().find(|p| [Lang::Nl, Lang::En].iter().any(|lang| p.name(*lang).eq_ignore_ascii_case(word)));
        let words = |row: &str| -> Vec<String> { row.split(',').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect() };
        let rows: Option<Vec<Vec<SheetPart>>> = text.split('/').map(words).filter(|row| !row.is_empty()).map(|row| row.iter().map(|w| part(w)).collect()).collect();
        let rows = rows.filter(|rows| !rows.is_empty())?;
        let all: Vec<SheetPart> = rows.iter().flatten().copied().collect();
        (0..all.len()).all(|k| all[k] == SheetPart::Empty || !all[..k].contains(&all[k])).then_some(rows)
    }
}

/// A rule of a view template: the elements a filter takes, and their look.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub key: String,
    pub names: Names,
    #[serde(default)]
    pub filter: Filter,
    #[serde(default)]
    pub look: Look,
}

/// A view template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewTemplate {
    /// Stable, lower case with hyphens.
    pub key: String,
    pub names: Names,
    /// The key of the template it builds on: that one says what this one leaves open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// The key of the kind of drawing of the drawing standard it is for ("floor-plan"); empty:
    /// every kind.
    #[serde(default)]
    pub kind: String,
    pub phase: Phase,
    /// The scale it is made for, as 1 to this; 0 (for every kind of drawing): the view's own.
    #[serde(default)]
    pub scale: u32,
    /// The look of what no rule takes.
    #[serde(default)]
    pub otherwise: Look,
    pub rules: Vec<Rule>,
    /// Whether dimensions and whether levels (peil) are written.
    #[serde(default)]
    pub dimensions: bool,
    #[serde(default)]
    pub levels: bool,
    /// A view made new of its kind of drawing follows it from the start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub for_new: bool,
    /// The key of the drawing set that annotates it, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawing_set: Option<String>,
    /// How the sheet of a piece drawn by it is put together, when it makes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<SheetLayout>,
}

impl ViewTemplate {
    pub fn name(&self, lang: Lang) -> &str {
        self.names.get(lang)
    }

    /// How `element` is drawn: the look of the first rule that takes it over the template's
    /// own, else the template's own.
    pub fn look(&self, element: &Described) -> Look {
        match self.rules.iter().find(|rule| rule.filter.takes(element)) {
            Some(rule) => rule.look.over(&self.otherwise),
            None => self.otherwise.clone(),
        }
    }

    /// The level of detail it shows what no rule takes at ([`crate::detail`]): what its own
    /// look says, else what its scale gives.
    pub fn level(&self) -> crate::detail::Detail {
        self.otherwise.detail.unwrap_or_else(|| detail_at(self.scale)).level()
    }

    /// Moves rule `key` one place up (tried sooner) or down; whether it moved.
    pub fn move_rule(&mut self, key: &str, up: bool) -> bool {
        let Some(at) = self.rules.iter().position(|r| r.key == key) else { return false };
        let to = if up { at.checked_sub(1) } else { Some(at + 1).filter(|to| *to < self.rules.len()) };
        to.map(|to| self.rules.swap(at, to)).is_some()
    }

    /// Adds a rule that is tried last, takes every element and leaves their look as it is, so it
    /// changes nothing until it is given classes and a look and moved up; its key.
    pub fn add_rule(&mut self, names: Names) -> String {
        let key = crate::first_free(1, |n| format!("rule-{n}"), |key| self.rules.iter().any(|r| r.key == key));
        self.rules.push(Rule { key: key.clone(), names, filter: Filter::default(), look: Look::default() });
        key
    }

    /// Takes rule `key` away; whether it had it.
    pub fn remove_rule(&mut self, key: &str) -> bool {
        let before = self.rules.len();
        self.rules.retain(|r| r.key != key);
        self.rules.len() != before
    }

    /// Whether it holds together: a key, a kind, a scale, and rules each once.
    pub fn check(&self) -> Result<(), LibraryError> {
        if self.key.trim().is_empty() || self.on.as_ref() == Some(&self.key) {
            return Err(LibraryError::NoKey);
        }
        if self.scale == 0 && !self.kind.trim().is_empty() {
            return Err(LibraryError::UnknownSetting("a scale".into()));
        }
        for (k, rule) in self.rules.iter().enumerate() {
            if rule.key.trim().is_empty() || self.rules[..k].iter().any(|r| r.key == rule.key) {
                return Err(LibraryError::Duplicate(rule.key.clone()));
            }
        }
        Ok(())
    }
}

/// How `element` is drawn by a pile of templates, the uppermost first (see the module). Whether it
/// shows and whether it is faint is said by the uppermost template with a rule that takes it, or
/// that hides what its rules do not take.
pub fn layered_look(pile: &[&ViewTemplate], element: &Described) -> Look {
    let mut out = Look::default();
    let mut said = false;
    for template in pile {
        let rule = template.rules.iter().find(|rule| rule.filter.takes(element));
        let own = template.look(element);
        if !said {
            if let Some(rule) = rule {
                (out.hidden, out.faint, said) = (rule.look.hidden, rule.look.faint, true);
            } else if template.otherwise.hidden || template.otherwise.faint {
                (out.hidden, out.faint, said) = (template.otherwise.hidden, template.otherwise.faint, true);
            }
        }
        let shows = (out.hidden, out.faint);
        out = Look { hidden: false, faint: false, ..out }.over(&own);
        (out.hidden, out.faint) = shows;
    }
    out
}

/// The path of the node of view template `key`.
pub fn path(key: &str) -> String {
    uuid(&format!("openaec-library/viewtemplate/{key}"))
}

/// The node of a view template.
pub fn node(template: &ViewTemplate) -> Value {
    json!({"path": path(&template.key), "attributes": {"bsi::ifc::prop::Name": template.name(Lang::En), VIEW_TEMPLATE: template}})
}

/// How much of an element a drawing at 1 : `scale` shows, by common Dutch practice: an outline
/// at 1:200 and smaller, one hatch at 1:100, the layers at 1:50, all of it from 1:20.
pub fn detail_at(scale: u32) -> Detail {
    match scale {
        0..=20 => Detail::Full,
        21..=50 => Detail::Layers,
        51..=100 => Detail::Coarse,
        _ => Detail::Outline,
    }
}

/// The view templates a library starts with: for each phase a floor plan, a section and an
/// elevation at the first scale the standard task description (DNR-STB 2014) or the law names
/// for it, and a detail at 1:5 from the final design on. What they show per phase and per scale
/// and where that comes from is in `docs/standards/drawing-rules-per-phase.md`.
///
/// - The sketch design has a plan alone, at 1:200; the preliminary design is at 1:200, the
///   final design, the permit and the technical design at 1:100, the construction design at
///   1:50.
/// - Detail follows the scale ([`detail_at`]); what is cut is hatched from 1:100, never in an
///   elevation.
/// - Fixed furnishing and grid lines show from the final design; services show faint from the
///   technical design; the parts of elements (studs, plates) show from 1:50 (LOD 350), what
///   fixes them (bolts, screws) from 1:20 (LOD 500).
/// - Dimensions and levels are written from the final design, as the permit asks them.
/// - A plan and a section name the drawing set that annotates them where the library has one
///   for their scale.
pub fn starter() -> Vec<ViewTemplate> {
    use Phase::*;
    let classes = |classes: &[&str]| Filter { classes: classes.iter().map(|c| c.to_string()).collect(), ..Filter::default() };
    let rule = |key: &str, nl: &str, en: &str, de: &str, fr: &str, filter: Filter, look: Look| Rule { key: key.into(), names: Names::new(nl, en, de, fr), filter, look };
    let faint = || Look { faint: true, ..Look::default() };
    let kinds = [
        ("floor-plan", ["plattegrond", "floor plan", "Grundriss", "plan d'étage"]),
        ("section", ["doorsnede", "section", "Schnitt", "coupe"]),
        ("elevation", ["aanzicht", "elevation", "Ansicht", "élévation"]),
        ("detail", ["detail", "detail", "Detail", "détail"]),
    ];
    let of = |kind: usize, phase: Phase, scale: u32| -> ViewTemplate {
        let (key, names) = kinds[kind];
        let detail = detail_at(scale);
        let name = |k: usize| format!("{} {} 1:{scale}", names[k], phase.code());
        let hatched = scale <= 100 && key != "elevation";
        let openings = match detail {
            Detail::Outline => Detail::Outline,
            Detail::Coarse => Detail::Coarse,
            _ => Detail::Full,
        };
        let mut rules = vec![
            rule("furnishing", "vaste inrichting", "fixed furnishing", "feste Einrichtung", "aménagement fixe", classes(&["IfcFurnishingElement", "IfcFurniture", "IfcSanitaryTerminal"]), if phase >= Final { faint() } else { Look::hidden() }),
            rule("services", "installaties", "services", "Haustechnik", "installations", classes(&["IfcPipeSegment", "IfcDuctSegment", "IfcCableCarrierSegment", "IfcFlowSegment", "IfcFlowTerminal"]), if phase >= Technical { faint() } else { Look::hidden() }),
            rule("grids", "stramienen", "grid lines", "Rasterlinien", "trames", classes(&["IfcGridAxis"]), if phase >= Final { Look::default() } else { Look::hidden() }),
            rule("openings", "deuren en ramen", "doors and windows", "Türen und Fenster", "portes et fenêtres", classes(&["IfcDoor", "IfcWindow"]), Look { detail: Some(openings), hatched: Some(false), ..Look::default() }),
            rule("parts", "onderdelen", "parts", "Bauteile", "pièces", classes(&["IfcMember", "IfcPlate"]), if detail >= Detail::Layers { Look::default() } else { Look::hidden() }),
            rule("fixings", "bevestigingsmiddelen", "fixings", "Verbindungsmittel", "fixations", classes(&crate::detail::FIXINGS), if detail >= Detail::Full { Look::default() } else { Look::hidden() }),
        ];
        if key == "elevation" {
            // what stands behind the facade is not cut: an elevation shows what is seen
            rules.push(rule("rooms", "ruimten", "rooms", "Räume", "pièces", classes(&["IfcSpace"]), Look::hidden()));
        }
        let drawing_set = match (key, scale, phase >= Final) {
            ("floor-plan", 100, true) => Some("architectural-plan-100"),
            ("floor-plan", 50, true) => Some("architectural-plan-50"),
            ("section", 50, true) => Some("architectural-section-50"),
            _ => None,
        };
        ViewTemplate {
            on: Some("architecture".into()),
            key: format!("{key}-{}-{scale}", phase.code().to_lowercase()),
            names: Names::new(&name(0), &name(1), &name(2), &name(3)),
            kind: key.into(),
            phase,
            scale,
            otherwise: Look { detail: Some(detail), hatched: Some(hatched), ..Look::default() },
            rules,
            dimensions: phase >= Final,
            levels: phase >= Final && key != "detail",
            for_new: false,
            drawing_set: drawing_set.map(str::to_string),
            sheet: None,
        }
    };
    let mut templates = vec![of(0, Sketch, 200)];
    for (phase, scale) in [(Preliminary, 200), (Final, 100), (Permit, 100), (Technical, 100), (Construction, 50)] {
        templates.extend((0..3).map(|kind| of(kind, phase, scale)));
        if phase >= Final {
            templates.push(of(3, phase, 5));
        }
    }
    templates.extend(layers());
    templates
}

/// The layers the drawings of an office are built from: general, a discipline on it, a trade on
/// fabrication, and the plans, sections and details of those.
fn layers() -> Vec<ViewTemplate> {
    let rule = |key: &str, nl: &str, en: &str, classes: &[&str], look: Look| Rule {
        key: key.into(),
        names: Names::new(nl, en, en, en),
        filter: Filter { classes: classes.iter().map(|c| c.to_string()).collect(), ..Filter::default() },
        look,
    };
    let layer = |key: &str, on: &str, nl: &str, en: &str, otherwise: Look, rules: Vec<Rule>| ViewTemplate {
        key: key.into(),
        names: Names::new(nl, en, en, en),
        on: Some(on.to_string()).filter(|on| !on.is_empty()),
        kind: String::new(),
        phase: Phase::Technical,
        scale: 0,
        otherwise,
        rules,
        dimensions: true,
        levels: true,
        for_new: false,
        drawing_set: None,
        sheet: None,
    };
    let drawing = |key: &str, on: &str, nl: &str, en: &str, kind: &str, scale: u32, rules: Vec<Rule>| ViewTemplate {
        kind: kind.into(),
        scale,
        otherwise: Look { detail: Some(detail_at(scale)), ..Look::default() },
        ..layer(key, on, nl, en, Look::default(), rules)
    };
    let shown = Look::default;
    let hidden = Look::hidden;
    let faint = || Look { faint: true, hatched: Some(false), ..Look::default() };
    let pens = |cut: &str, beyond: &str| Look { cut: Some(cut.into()), beyond: Some(beyond.into()), ..Look::default() };
    let hatched = || Look { hatched: Some(true), ..Look::default() };
    use SheetPart::*;
    // a piece as it is made: measured in chains, and what is cast in labelled
    let made = |rows: Vec<Vec<SheetPart>>| Some(SheetLayout { rows, chains: true, label_cast_in: true, ..SheetLayout::default() });
    // the bars in it: labelled, with the whole sizes of the piece
    let bars_in = |rows: Vec<Vec<SheetPart>>| Some(SheetLayout { rows, label_bars: true, ..SheetLayout::default() });
    let sheet = |of: ViewTemplate, sheet: Option<SheetLayout>| ViewTemplate { sheet, ..of };
    let formwork = || vec![rule("reinforcement", "wapening", "reinforcement", &BARS, hidden())];
    // (the bars are what it is about: the concrete round them is thin and not hatched)
    let reinforcement = || vec![rule("concrete", "beton", "concrete", &BEARING, Look { hatched: Some(false), ..pens("0.25", "0.18") })];
    // (only what the rules name shows)
    let nothing_else = hidden;
    const SERVICES: [&str; 8] = ["IfcPipeSegment", "IfcPipeFitting", "IfcDuctSegment", "IfcDuctFitting", "IfcCableCarrierSegment", "IfcCableCarrierFitting", "IfcFlowSegment", "IfcFlowTerminal"];
    // what stands on them or is fed by them: what a plan of the services is about too
    const TERMINALS: [&str; 24] = [
        "IfcAirTerminal", "IfcSanitaryTerminal", "IfcWasteTerminal", "IfcSpaceHeater", "IfcBoiler", "IfcPump", "IfcFan", "IfcUnitaryEquipment", "IfcEnergyConversionDevice", "IfcValve", "IfcFlowMeter", "IfcFireSuppressionTerminal",
        "IfcDamper", "IfcDuctSilencer", "IfcTank", "IfcOutlet", "IfcLightFixture", "IfcElectricDistributionBoard", "IfcSwitchingDevice", "IfcUnitaryControlElement", "IfcSensor", "IfcController", "IfcCableSegment", "IfcFlowFitting",
    ];
    const FURNISHING: [&str; 3] = ["IfcFurnishingElement", "IfcFurniture", "IfcSanitaryTerminal"];
    const BEARING: [&str; 7] = ["IfcWall", "IfcSlab", "IfcBeam", "IfcColumn", "IfcFooting", "IfcPile", "IfcStair"];
    const CAST_IN: [&str; 2] = ["IfcDiscreteAccessory", "IfcBuildingElementProxy"];
    const BARS: [&str; 2] = ["IfcReinforcingBar", "IfcReinforcingMesh"];
    let mut architecture = layer("architecture", "general", "bouwkundig", "architectural", shown(), vec![
        rule("services", "installaties", "services", &SERVICES, hidden()),
        rule("reinforcement", "wapening", "reinforcement", &BARS, hidden()),
        rule("openings", "deuren en ramen", "doors and windows", &["IfcDoor", "IfcWindow"], Look { hatched: Some(false), ..shown() }),
    ]);
    architecture.names = Names::new("bouwkundig", "architectural", "Architektur", "architecture");
    // the piles are what it is about: the foundation on them in outline, and nothing else
    let mut piles = drawing("structure-pile-plan", "structure", "palenplan", "pile plan", "pile-plan", 100, vec![
        rule("piles", "palen", "piles", &["IfcPile"], Look { hatched: Some(false), ..pens("0.5", "0.5") }),
        rule("foundation", "fundering", "foundation", &["IfcFooting"], Look { hatched: Some(false), ..pens("0.25", "0.18") }),
    ]);
    let coded = |cut: &str, beyond: &str| Rule {
        filter: Filter { classes: vec!["IfcBeam".into(), "IfcSlab".into()], codes: vec!["11".into(), "13".into(), "16".into()], ..Filter::default() },
        ..rule("foundation-by-code", "funderingsbalken en -platen", "foundation beams and slabs", &[], Look { hatched: Some(false), ..pens(cut, beyond) })
    };
    piles.rules.push(coded("0.25", "0.18"));
    (piles.otherwise.hidden, piles.for_new) = (true, true);
    // the foundation as it is cut or seen, on piles, with what stands on it thin
    let mut foundation = drawing("structure-foundation-plan", "structure", "funderingsplattegrond", "foundation plan", "foundation-plan", 50, vec![
        rule("foundation", "fundering", "foundation", &["IfcFooting"], pens("0.5", "0.35")),
        rule("piles", "palen", "piles", &["IfcPile"], Look { hatched: Some(false), ..pens("0.25", "0.18") }),
        rule("above", "wat op de fundering staat", "what stands on the foundation", &["IfcWall", "IfcColumn", "IfcSlab"], Look { hatched: Some(false), ..pens("0.25", "0.13") }),
    ]);
    foundation.rules.insert(0, coded("0.5", "0.35"));
    (foundation.otherwise.hidden, foundation.for_new) = (true, true);
    let mut plan = drawing("architecture-plan", "architecture", "plattegrond", "floor plan", "floor-plan", 50, Vec::new());
    plan.drawing_set = Some("architectural-plan-50".into());
    vec![
        layer("general", "", "algemeen", "general", hatched(), Vec::new()),
        architecture,
        plan,
        drawing("architecture-section", "architecture", "doorsnede", "section", "section", 50, Vec::new()),
        drawing("architecture-detail", "architecture", "detail", "detail", "detail", 5, Vec::new()),
        layer("structure", "general", "constructief", "structural", shown(), vec![
            rule("bearing", "draagconstructie", "load-bearing structure", &BEARING, Look { hatched: Some(true), ..pens("0.5", "0.25") }),
            rule("finishes", "inrichting en afwerking", "furnishing and finishes", &[&FURNISHING[..], &["IfcCovering", "IfcSpace"]].concat(), hidden()),
            rule("services", "installaties", "services", &SERVICES, hidden()),
            rule("reinforcement", "wapening", "reinforcement", &BARS, hidden()),
            rule("openings", "deuren, ramen en vliesgevels", "doors, windows and curtain walls", &["IfcDoor", "IfcWindow", "IfcCurtainWall", "IfcPlate"], faint()),
        ]),
        drawing("structure-plan", "structure", "plattegrond", "plan", "structural-plan", 50, Vec::new()),
        piles,
        foundation,
        drawing("structure-section", "structure", "doorsnede", "section", "section", 50, Vec::new()),
        drawing("structure-detail", "structure", "detail", "detail", "structural-detail", 10, Vec::new()),
        layer("services", "general", "installaties", "MEP", faint(), vec![
            rule("services", "installaties", "services", &[&SERVICES[..], &TERMINALS].concat(), pens("0.35", "0.35")),
            rule("reinforcement", "wapening", "reinforcement", &BARS, hidden()),
        ]),
        drawing("services-plan", "services", "plattegrond", "plan", "services-plan", 50, Vec::new()),
        drawing("services-section", "services", "doorsnede", "section", "section", 50, Vec::new()),
        layer("fabrication", "general", "fabricage", "fabrication", Look { detail: Some(Detail::Full), hatched: Some(true), ..shown() }, vec![
            rule("rooms", "ruimten en inrichting", "rooms and furnishing", &[&FURNISHING[..], &["IfcSpace"]].concat(), hidden()),
        ]),
        sheet(layer("fabrication-steel", "fabrication", "staal", "steel", nothing_else(), vec![
            rule("steel", "profielen en platen", "sections and plates", &["IfcBeam", "IfcColumn", "IfcMember", "IfcPlate"], pens("0.5", "0.25")),
            rule("connections", "bouten, lassen en hulpstukken", "bolts, welds and accessories", &["IfcFastener", "IfcMechanicalFastener", "IfcDiscreteAccessory", "IfcElementAssembly"], pens("0.35", "0.18")),
        ]), made(vec![vec![Plan, Isometric], vec![LongSection, CrossSection]])),
        layer("fabrication-concrete", "fabrication", "beton", "concrete", nothing_else(), vec![
            rule("concrete", "beton", "concrete", &BEARING, pens("0.5", "0.25")),
            rule("cast-in", "instortvoorzieningen", "cast-in items", &CAST_IN, pens("0.35", "0.25")),
            rule("reinforcement", "wapening", "reinforcement", &BARS, pens("0.35", "0.35")),
        ]),
        layer("fabrication-prefab-concrete", "fabrication-concrete", "prefab beton", "prefab concrete", shown(), vec![
            rule("piles", "palen", "piles", &["IfcPile"], hidden()),
        ]),
        sheet(layer("fabrication-prefab-concrete-formwork", "fabrication-prefab-concrete", "vormtekening", "formwork drawing", shown(), formwork()), made(vec![vec![Plan, Isometric], vec![LongSection, CrossSection]])),
        sheet(layer("fabrication-prefab-concrete-reinforcement", "fabrication-prefab-concrete", "wapeningstekening", "reinforcement drawing", shown(), reinforcement()), bars_in(vec![vec![Plan, BarSchedule], vec![LongSection, CrossSection]])),
        // a hull: a floor with walls round it, watertight, that floats
        layer("fabrication-prefab-concrete-hull", "fabrication-prefab-concrete", "betonbak", "concrete hull", shown(), vec![
            rule("above", "wat op de bak staat", "what stands on the hull", &["IfcRoof", "IfcCovering", "IfcCurtainWall", "IfcDoor", "IfcWindow"], hidden()),
            // (its walls and floors of building systems, not the concrete of the hull itself)
            Rule {
                filter: Filter { classes: vec!["IfcWall".into(), "IfcSlab".into()], property: Some(("Building system".into(), String::new())), ..Filter::default() },
                ..rule("systems-above", "bouwsystemen op de bak", "building systems on the hull", &[], hidden())
            },
        ]),
        sheet(layer("fabrication-prefab-concrete-hull-formwork", "fabrication-prefab-concrete-hull", "vormtekening", "formwork drawing", shown(), formwork()), made(vec![vec![Plan, Isometric, CastInSchedule], vec![LongSection, CrossSection]])),
        sheet(layer("fabrication-prefab-concrete-hull-reinforcement", "fabrication-prefab-concrete-hull", "wapeningstekening", "reinforcement drawing", shown(), reinforcement()), bars_in(vec![vec![Plan, Isometric, BarSchedule], vec![LongSection, CrossSection]])),
        sheet(layer("fabrication-wood", "fabrication", "houtskeletbouw", "wood framing", nothing_else(), vec![
            rule("framing", "stijlen, regels en balken", "studs, plates and beams", &["IfcMember", "IfcBeam", "IfcColumn"], pens("0.5", "0.25")),
            rule("panels", "elementen en beplating", "panels and sheathing", &["IfcWall", "IfcSlab", "IfcRoof", "IfcPlate", "IfcCovering"], pens("0.35", "0.18")),
            rule("connections", "verbindingsmiddelen", "fixings", &["IfcFastener", "IfcMechanicalFastener", "IfcDiscreteAccessory"], pens("0.25", "0.18")),
        ]), made(vec![vec![Plan, Isometric], vec![LongSection, CrossSection]])),
        // a prefab unit as the workshop makes it: its drawings to the left, its lists to the right
        sheet(layer(UNIT_SHEET, "fabrication-wood", "elementtekening", "element drawing", shown(), Vec::new()), made(vec![
            vec![Upright, Front, MaterialList, Code],
            vec![Empty, Level, Quantities, UnitList],
            vec![Empty, Empty, Isometric],
            vec![Empty, Empty, Notes],
        ])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn element(class: &str) -> Described {
        Described { class: class.into(), ..Described::default() }
    }

    fn template(key: &str) -> ViewTemplate {
        starter().into_iter().find(|t| t.key == key).unwrap_or_else(|| panic!("{key}"))
    }

    #[test]
    fn the_starter_templates_hold_together_and_are_for_the_dutch_standard() {
        let standard = crate::drawing::Standard::netherlands();
        let sets = crate::annotate::starter();
        let templates = starter();
        let (layers, templates): (Vec<_>, Vec<_>) = templates.into_iter().partition(|t| t.on.as_deref() != Some("architecture") || t.key.starts_with("architecture"));
        assert_eq!(templates.len(), 20, "a plan in the sketch design, three views in five phases, a detail from the final design on");
        // the layers: each on one there is, for a kind of the standard or for every kind
        for t in &layers {
            t.check().unwrap_or_else(|e| panic!("{}: {e}", t.key));
            assert!(t.on.as_ref().is_none_or(|on| layers.iter().any(|l| l.key == *on)), "{}: builds on nothing", t.key);
            assert!(t.kind.is_empty() || standard.kinds.iter().any(|k| k.key == t.kind), "{}: no kind {}", t.key, t.kind);
            for pen in t.rules.iter().flat_map(|r| [&r.look.cut, &r.look.beyond]).flatten() {
                assert!(standard.pen(pen).is_some(), "{}: no pen {pen}", t.key);
            }
        }
        assert_eq!(templates.iter().map(|t| t.key.as_str()).collect::<HashSet<_>>().len(), templates.len());
        for t in &templates {
            t.check().unwrap_or_else(|e| panic!("{}: {e}", t.key));
            assert!(standard.kinds.iter().any(|k| k.key == t.kind), "{}: no kind {}", t.key, t.kind);
            // the drawing set it names is one of the library's, for its kind and its scale
            if let Some(set) = &t.drawing_set {
                let of = sets.iter().find(|s| s.key == *set).unwrap_or_else(|| panic!("{}: no drawing set {set}", t.key));
                assert_eq!((of.kind.as_str(), of.scale), (t.kind.as_str(), Some(t.scale)), "{}", t.key);
            }
        }
        // the scales of the standard task description and of the law, per phase
        let plans: Vec<(Phase, u32)> = templates.iter().filter(|t| t.kind == "floor-plan").map(|t| (t.phase, t.scale)).collect();
        assert_eq!(plans, [(Phase::Sketch, 200), (Phase::Preliminary, 200), (Phase::Final, 100), (Phase::Permit, 100), (Phase::Technical, 100), (Phase::Construction, 50)]);
        assert!(templates.iter().filter(|t| t.kind == "detail").all(|t| t.scale == 5 && t.phase >= Phase::Final));
        assert_eq!((template("floor-plan-do-100").name(Lang::Nl), template("section-uo-50").name(Lang::En)), ("plattegrond DO 1:100", "section UO 1:50"));
        assert_eq!(Phase::ALL.map(Phase::code), ["SO", "VO", "DO", "OV", "TO", "UO"]);
    }

    #[test]
    fn a_hull_has_a_formwork_and_a_reinforcement_drawing_each_with_its_sheet() {
        let library = crate::Library::starter();
        let keys = |of: &str| library.sheet_templates(of).iter().map(|t| t.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys("fabrication-prefab-concrete-hull"), ["fabrication-prefab-concrete-hull-formwork", "fabrication-prefab-concrete-hull-reinforcement"]);
        assert_eq!(keys("fabrication-prefab-concrete"), ["fabrication-prefab-concrete-formwork", "fabrication-prefab-concrete-reinforcement"]);
        assert_eq!(keys("fabrication-steel"), ["fabrication-steel"]);
        assert!(keys("architecture").is_empty());
        // the sheet of a prefab unit is no drawing of an assembly; an empty place may come twice
        assert_eq!(keys("fabrication-wood"), ["fabrication-wood"]);
        let unit = library.template_known(UNIT_SHEET).unwrap().sheet.clone().unwrap();
        assert!(unit.of_unit() && unit.rows.iter().flatten().any(|p| *p == SheetPart::Code));
        assert!(unit.text(Lang::Nl).starts_with("verticale doorsnede, vooraanzicht, materiaalstaat, QR-code / leeg, horizontale doorsnede, hoeveelhedenstaat"));
        assert_eq!([Lang::Nl, Lang::En].map(|lang| SheetLayout::rows_of(&unit.text(lang))), [Some(unit.rows.clone()), Some(unit.rows.clone())]);
        // both show the piece from a corner; the bars are on the second alone
        let drawings = library.sheet_templates("fabrication-prefab-concrete-hull");
        for (t, bars) in drawings.iter().zip([false, true]) {
            let sheet = t.sheet.as_ref().unwrap();
            assert!(sheet.rows.iter().flatten().any(|p| *p == SheetPart::Isometric));
            assert_eq!((sheet.label_bars, sheet.chains), (bars, !bars));
            assert_eq!(layered_look(&library.template_pile(&t.key), &element("IfcReinforcingBar")).hidden, !bars);
        }
        // the layout in words, and back
        let sheet = drawings[0].sheet.as_ref().unwrap();
        assert_eq!(sheet.text(Lang::Nl), "plattegrond, isometrie, instortstaat / langsdoorsnede, dwarsdoorsnede");
        assert_eq!(SheetLayout::rows_of(&sheet.text(Lang::En)), Some(sheet.rows.clone()));
        assert!(SheetLayout::rows_of("plan, plan").is_none() && SheetLayout::rows_of("plan, roof").is_none() && SheetLayout::rows_of(" / ").is_none());
    }

    #[test]
    fn detail_rises_with_the_scale() {
        assert_eq!([500, 200, 100, 50, 20, 5, 1].map(detail_at), [Detail::Outline, Detail::Outline, Detail::Coarse, Detail::Layers, Detail::Full, Detail::Full, Detail::Full]);
        let wall = element("IfcWall");
        let look = |key: &str| template(key).look(&wall);
        // a wall: an outline without hatch in the sketch, one hatch in the final design, its
        // layers in the construction design, all of it in a detail; never hatched in an elevation
        assert_eq!((look("floor-plan-so-200").detail, look("floor-plan-so-200").hatched), (Some(Detail::Outline), Some(false)));
        assert_eq!((look("floor-plan-do-100").detail, look("floor-plan-do-100").hatched), (Some(Detail::Coarse), Some(true)));
        assert_eq!((look("floor-plan-uo-50").detail, look("detail-to-5").detail), (Some(Detail::Layers), Some(Detail::Full)));
        assert_eq!(look("elevation-do-100").hatched, Some(false));
    }

    #[test]
    fn what_shows_follows_the_phase() {
        let shows = |key: &str, class: &str| {
            let look = template(key).look(&element(class));
            (!look.hidden, look.faint)
        };
        // furnishing and grid lines from the final design, services faint from the technical one
        assert_eq!((shows("floor-plan-vo-200", "IfcFurniture"), shows("floor-plan-do-100", "IfcFurniture")), ((false, false), (true, true)));
        assert_eq!((shows("floor-plan-vo-200", "IfcGridAxis"), shows("floor-plan-ov-100", "IfcGridAxis")), ((false, false), (true, false)));
        assert_eq!((shows("floor-plan-do-100", "IfcDuctSegment"), shows("floor-plan-to-100", "IfcDuctSegment")), ((false, false), (true, true)));
        // the parts of elements from 1:50
        assert_eq!((shows("section-to-100", "IfcMember"), shows("section-uo-50", "IfcMember")), ((false, false), (true, false)));
        // a room shows in a plan, not in an elevation
        assert_eq!((shows("floor-plan-vo-200", "IfcSpace"), shows("elevation-vo-200", "IfcSpace")), ((true, false), (false, false)));
        // doors and windows: an opening at 1:200, with their frames at 1:50
        let door = |key: &str| template(key).look(&element("IfcDoor")).detail;
        assert_eq!((door("floor-plan-vo-200"), door("floor-plan-do-100"), door("floor-plan-uo-50")), (Some(Detail::Outline), Some(Detail::Coarse), Some(Detail::Full)));
        // dimensions and levels from the final design, as the permit asks them
        let written = |key: &str| (template(key).dimensions, template(key).levels);
        assert_eq!((written("floor-plan-vo-200"), written("floor-plan-ov-100"), written("detail-do-5")), ((false, false), (true, true), (true, false)));
        assert_eq!((template("floor-plan-ov-100").drawing_set.as_deref(), template("floor-plan-uo-50").drawing_set.as_deref(), template("floor-plan-vo-200").drawing_set), (Some("architectural-plan-100"), Some("architectural-plan-50"), None));
    }

    #[test]
    fn a_rules_look_stands_over_the_templates_own_and_a_template_reads_back() {
        let mut t = template("floor-plan-do-100");
        // an office draws loadbearing walls in a heavier pen: the first rule that takes a wall
        t.rules.insert(0, Rule { key: "bearing".into(), names: Names::same("dragend"), filter: Filter { classes: vec!["IfcWall".into()], property: Some(("LoadBearing".into(), "true".into())), ..Filter::default() }, look: Look { cut: Some("0.7".into()), ..Look::default() } });
        t.check().unwrap();
        let bearing = Described { class: "IfcWall".into(), props: vec![("LoadBearing".into(), "true".into())], ..Described::default() };
        assert_eq!(t.look(&bearing), Look { cut: Some("0.7".into()), detail: Some(Detail::Coarse), hatched: Some(true), ..Look::default() });
        assert_eq!(t.look(&element("IfcWall")).cut, None);
        // what does not hold together is refused
        let mut twice = t.clone();
        twice.rules.push(twice.rules[0].clone());
        assert!(twice.check().is_err() && ViewTemplate { scale: 0, ..t.clone() }.check().is_err() && ViewTemplate { key: String::new(), ..t.clone() }.check().is_err());
        let written = node(&t);
        assert_eq!(written["attributes"]["bsi::ifc::prop::Name"], "floor plan DO 1:100");
        // a look writes what it sets and no more
        assert_eq!(written["attributes"][VIEW_TEMPLATE]["rules"][0]["look"], json!({"cut": "0.7"}));
        assert_eq!(serde_json::from_value::<ViewTemplate>(written["attributes"][VIEW_TEMPLATE].clone()).unwrap(), t);
    }
    #[test]
    fn a_template_asks_a_level_of_detail_and_its_rules_are_moved() {
        use crate::detail::Detail as Level;
        assert_eq!(Detail::ALL.map(Detail::level), [Level::D200, Level::D350, Level::D350, Level::D500]);
        let mut library = crate::Library::starter();
        let level = |key: &str| library.view_template(key).expect(key).level();
        assert_eq!((level("floor-plan-so-200"), level("floor-plan-do-100"), level("floor-plan-uo-50")), (Level::D200, Level::D350, Level::D350));
        assert!(library.view_templates.iter().filter(|t| t.kind == "detail").all(|t| t.level() == Level::D500));
        // a build-up as a drawing of a detail shows it
        let wall = library.buildups.iter().find(|b| b.layers.len() >= 3).expect("a layered build-up").clone();
        assert_eq!(wall.drawn(Detail::Outline).iter().map(|b| b.material).collect::<Vec<_>>(), [None]);
        let coarse = wall.drawn(Detail::Coarse);
        let thickest = wall.layers.iter().map(|l| l.thickness).fold(0.0, f64::max);
        assert_eq!((coarse.len(), coarse[0].thickness), (1, wall.thickness()));
        assert!(wall.layers.iter().any(|l| Some(l.material.as_str()) == coarse[0].material && l.thickness == thickest));
        assert_eq!((wall.drawn(Detail::Layers).len(), wall.drawn(Detail::Full).len()), (wall.layers.len(), wall.layers.len()));
        // a project takes a template as a copy and changes the order of its rules
        let from = library.view_template("floor-plan-do-100").unwrap().clone();
        let key = library.copy_view_template(&from);
        assert_eq!(key, "floor-plan-do-100-2");
        let template = library.view_template_mut(&key).unwrap();
        let first = template.rules[0].key.clone();
        assert!(template.move_rule(&first, false) && template.rules[1].key == first && !template.move_rule("nothing", true));
        assert!(template.remove_rule(&first) && !template.remove_rule(&first) && template.check().is_ok());
        let file = crate::ifcx::file(&library, "test", "test", "2026-11-23T00:00:00Z");
        assert_eq!(crate::ifcx::read(&file).unwrap().view_template(&key), library.view_template(&key));
        assert!(library.remove_view_template(&key) && !library.remove_view_template(&key));
        assert_eq!(library.view_template("floor-plan-do-100"), Some(&from));
    }

    #[test]
    fn a_template_says_only_what_is_different_from_the_one_it_builds_on() {
        let library = crate::Library::starter();
        let look = |key: &str, class: &str| layered_look(&library.template_pile(key), &element(class));
        let keys = |key: &str| library.template_pile(key).iter().map(|t| t.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys("fabrication-prefab-concrete-formwork"), ["fabrication-prefab-concrete-formwork", "fabrication-prefab-concrete", "fabrication-concrete", "fabrication", "general"]);
        // concrete shows its concrete and its bars, hatched as fabrication says, and nothing else
        let slab = look("fabrication-prefab-concrete", "IfcSlab");
        assert_eq!((slab.hidden, slab.cut.as_deref(), slab.hatched, slab.detail), (false, Some("0.5"), Some(true), Some(Detail::Full)));
        assert!(!look("fabrication-prefab-concrete", "IfcReinforcingBar").hidden && look("fabrication-prefab-concrete", "IfcDoor").hidden);
        // the formwork drawing leaves the bars out; the reinforcement drawing has them, in concrete that is not hatched
        assert!(look("fabrication-prefab-concrete-formwork", "IfcReinforcingBar").hidden && !look("fabrication-prefab-concrete-formwork", "IfcSlab").hidden);
        assert_eq!((look("fabrication-prefab-concrete-reinforcement", "IfcSlab").hatched, look("fabrication-prefab-concrete-reinforcement", "IfcReinforcingBar").hidden), (Some(false), false));
        // an upper template shows again what a lower one hides
        assert!(look("architecture", "IfcDuctSegment").hidden && !look("floor-plan-to-100", "IfcDuctSegment").hidden);
        // the building stands faint behind its services
        assert_eq!((look("services-plan", "IfcWall").faint, look("services-plan", "IfcPipeSegment").faint), (true, false));
        // a ring of templates ends
        let mut ring = library.clone();
        ring.view_template_mut("general").unwrap().on = Some("structure".into());
        assert_eq!(ring.template_pile("structure-plan").len(), 3);
        // a library without the layers it names takes the starter's
        let project = library.only_view_template("structure-plan").unwrap();
        assert_eq!(project.template_pile("structure-plan").len(), 3);
        assert!(library.template_pile("no-such").is_empty());
    }

    #[test]
    fn a_rule_added_is_tried_last_and_changes_nothing_until_it_is_set() {
        let mut library = crate::Library::starter();
        let key = library.copy_view_template(&library.view_template("floor-plan-do-100").unwrap().clone());
        let template = library.view_template_mut(&key).unwrap();
        let wall = Described { class: "IfcWall".into(), ..Described::default() };
        let furniture = Described { class: "IfcFurniture".into(), ..Described::default() };
        let before = (template.look(&wall), template.look(&furniture));
        let rule = template.add_rule(Names::same("New rule"));
        assert_eq!((rule.as_str(), template.rules.last().map(|r| r.key.as_str())), ("rule-1", Some("rule-1")));
        assert_eq!(template.add_rule(Names::same("New rule")), "rule-2");
        assert!(template.check().is_ok());
        // an empty rule at the end takes what no rule took and leaves its look: nothing changes
        assert_eq!((template.look(&wall), template.look(&furniture)), before);
        // given classes and a look, and moved before the others, it draws those its way
        let last = template.rules.last_mut().unwrap();
        last.filter.classes = vec!["IfcFurniture".into()];
        last.look = Look::hidden();
        assert_eq!(template.look(&furniture), before.1, "the rule for furnishing is tried sooner");
        while template.move_rule("rule-2", true) {}
        assert!(template.look(&furniture).hidden && template.look(&wall) == before.0);
    }

    #[test]
    fn a_pile_plan_shows_the_piles_and_the_foundation_and_a_library_says_what_new_views_follow() {
        let mut library = crate::Library::starter();
        let pile = |library: &crate::Library| library.template_for_new("pile-plan");
        assert_eq!(pile(&library).as_deref(), Some("structure-pile-plan"));
        assert_eq!(library.template_for_new("floor-plan"), None, "a floor plan is drawn as it was");
        let look = |key: &str, element: &Described| layered_look(&crate::Library::starter().template_pile(key), element);
        assert!(!look("structure-pile-plan", &element("IfcPile")).hidden && !look("structure-pile-plan", &element("IfcFooting")).hidden);
        assert!(["IfcWall", "IfcSlab", "IfcFurniture"].iter().all(|class| look("structure-pile-plan", &element(class)).hidden));
        let raft = Described { code: "13.2".into(), ..element("IfcSlab") };
        assert!(!look("structure-pile-plan", &raft).hidden);
        assert!(!look("structure-foundation-plan", &element("IfcWall")).hidden && look("structure-foundation-plan", &element("IfcFurniture")).hidden);
        // the library's own copy says itself whether it is for new views
        let own = library.view_templates.iter_mut().find(|t| t.key == "structure-pile-plan").expect("the starter library has it");
        own.for_new = false;
        let own = own.clone();
        assert_eq!(pile(&library), None);
        library.view_templates.push(ViewTemplate { key: "ours".into(), for_new: true, ..own });
        assert_eq!(pile(&library).as_deref(), Some("ours"));
    }
}
