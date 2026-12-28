//! Rule sets: what a project agrees to check its models on, kept in one file.
//!
//! A rule set names the information checks (IDS files, the built-in model checks, the BIM basis
//! ILS profile) and the clash tests (which elements against which, crossing or clearance, how
//! strict). It is a JSON file (`.rules.json`) that travels with the project; the app comes with
//! a few to start from, among them the Dutch BIM basis ILS and the norm of the
//! Rijksvastgoedbedrijf as IDS files of its own (`builtin:` paths, see [`builtin_ids`]).

use std::path::{Path, PathBuf};

/// The IDS files the app comes with: their `builtin:` name, what they are called and their text.
pub const BUILTIN_IDS: [(&str, &str, &str); 2] = [
    ("builtin:nl-bim-basis-ils", "NL BIM Basis ILS", include_str!("../../../../assets/ids/NL_BIM_Basis_ILS_v2.ids")),
    ("builtin:rvb-bim-norm", "RVB BIM-norm 1.1", include_str!("../../../../assets/ids/RVB_BIM_Norm_v1.1.ids")),
];

/// The text of an IDS a rule set names: one the app comes with, or a file.
pub fn ids_text(path: &Path) -> Result<String, String> {
    match BUILTIN_IDS.iter().find(|(key, ..)| Path::new(key) == path) {
        Some((.., text)) => Ok(text.to_string()),
        None => std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display())),
    }
}

/// What an IDS a rule set names is called: the name of one the app comes with, or the file's.
pub fn ids_name(path: &Path) -> String {
    match BUILTIN_IDS.iter().find(|(key, ..)| Path::new(key) == path) {
        Some((_, name, _)) => name.to_string(),
        None => path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

fn builtin_ids(key: &str) -> PathBuf {
    PathBuf::from(key)
}

fn is_builtin(path: &Path) -> bool {
    path.to_str().is_some_and(|p| p.starts_with("builtin:"))
}

pub use crate::app::kinds::validator::rules::Selector;

#[easy_ext::ext(SelectorExt)]
pub impl Selector {
    /// Elements of these classes.
    fn classes(classes: &[&str]) -> Selector {
        Selector { classes: classes.iter().map(|c| c.to_string()).collect(), ..Selector::default() }
    }

    /// Whether it takes every element.
    fn is_all(&self) -> bool {
        self.models.is_empty() && self.layers.is_empty() && self.classes.is_empty() && self.names.is_empty() && self.found_by.is_empty() && self.only.is_empty() && self.except.is_empty()
    }

    /// Whether it takes element `id` of this model, layer and class.
    fn takes_element(&self, id: u64, model: &str, layer: &str, class: &str) -> bool {
        (self.only.is_empty() || self.only.binary_search(&id).is_ok()) && self.except.binary_search(&id).is_err() && self.takes(model, layer, class)
    }

    /// Whether it takes an element of this model, layer and class.
    fn takes(&self, model: &str, layer: &str, class: &str) -> bool {
        let any = |list: &[String], name: &str| list.is_empty() || list.iter().any(|pattern| matches(pattern, name));
        any(&self.models, model) && any(&self.layers, layer) && any(&self.classes, class)
    }

    /// Whether it takes an element of this name: any, unless it names some.
    fn takes_name(&self, name: &str) -> bool {
        self.names.is_empty() || self.names.iter().any(|pattern| matches(pattern, name))
    }

    /// What it takes, in words: `IfcBeam, IfcColumn`, or `everything`.
    fn summary(&self, everything: &str) -> String {
        let mut parts: Vec<String> = self.models.iter().chain(&self.layers).chain(&self.classes).chain(&self.names).cloned().collect();
        if !self.found_by.trim().is_empty() {
            parts.push(format!("↳ {}", self.found_by.trim()));
        }
        if parts.is_empty() { everything.to_string() } else { parts.join(", ") }
    }
}

/// The regular expression of a pattern written as one, between slashes: `/^W-\d{3}$/`.
fn expression(pattern: &str) -> Option<&str> {
    pattern.trim().strip_prefix('/')?.strip_suffix('/').filter(|e| !e.is_empty())
}

/// What is wrong with a pattern that is a regular expression, for beside the field it is typed
/// in; None for one that reads, and for every other pattern.
pub fn pattern_error(pattern: &str) -> Option<String> {
    bim_validator_core::expression_finds(expression(pattern)?, "").err()
}

/// Whether `value` fits `pattern` as a whole, with `*`, `?` and `|` (see
/// [`crate::scene::pattern::fits`]), or holds what the regular expression between slashes finds.
pub fn fits(pattern: &str, value: &str) -> bool {
    match expression(pattern) {
        Some(e) => bim_validator_core::expression_finds(e, value).unwrap_or(false),
        None => crate::scene::pattern::fits(pattern, value),
    }
}

/// What stands between the classes of an element that has more than one in a classification.
pub const BETWEEN_CLASSES: &str = "; ";

/// Whether the value of property `key` matches `pattern`: of a classification that gives an
/// element more classes, any of them.
pub fn value_matches(key: &str, pattern: &str, value: &str) -> bool {
    if key.starts_with(crate::classify::CLASSIFICATION) || [crate::inform::IN_FILE, crate::inform::GROUPS].contains(&key) {
        return value.split(BETWEEN_CLASSES).any(|class| matches(pattern, class));
    }
    matches(pattern, value)
}

/// Whether `name` fits `pattern`: holds it, or with `*` at an end starts or ends with it; or a
/// regular expression between slashes.
pub fn matches(pattern: &str, name: &str) -> bool {
    if let Some(e) = expression(pattern) {
        return bim_validator_core::expression_finds(e, name).unwrap_or(false);
    }
    // choices between bars: any of them
    if pattern.contains('|') {
        return pattern.split('|').any(|choice| !choice.trim().is_empty() && matches(choice, name));
    }
    let (pattern, name) = (pattern.trim().to_lowercase(), name.to_lowercase());
    match (pattern.strip_prefix('*'), pattern.strip_suffix('*')) {
        (Some(rest), _) if rest.ends_with('*') => name.contains(rest.trim_end_matches('*')),
        (Some(end), _) => name.ends_with(end),
        (_, Some(start)) => name.starts_with(start),
        _ => name == pattern || (!pattern.is_empty() && name.contains(&pattern)),
    }
}

/// The layers that hold openings and steel: Revit categories and IFC classes, as the readers
/// name them.
const OPENINGS: [&str; 6] = ["*Windows", "*Doors", "*IfcWindow*", "*IfcDoor*", "*Ramen", "*Deuren"];
const STEEL: [&str; 6] = ["*Structural framing", "*Columns", "*Structural columns", "*IfcBeam*", "*IfcColumn*", "*IfcMember*"];

pub use crate::app::kinds::validator::rules::ClashKind;

pub use crate::app::kinds::validator::rules::Measure;

pub use crate::app::kinds::validator::rules::Severity;

pub use crate::app::kinds::validator::rules::ClassPair;

pub use crate::app::kinds::validator::rules::ClashRule;

#[easy_ext::ext(ClashRuleExt)]
pub impl ClashRule {
    /// The geometric test it asks for.
    fn test(&self) -> super::clash::Test {
        match self.kind {
            ClashKind::Hard => super::clash::Test::Hard { tolerance: self.tolerance_mm.max(0.0) / 1000.0 },
            ClashKind::Clearance => super::clash::Test::Clearance { distance: self.clearance_mm.max(0.0) / 1000.0 },
            // a sight-line test looks along lines, not at crossings
            ClashKind::Sight => super::clash::Test::Hard { tolerance: 0.0 },
            // a frame test looks for what is missing, not at crossings
            ClashKind::Frame => super::clash::Test::Hard { tolerance: 0.0 },
            // how far over, in the same field as the clearance
            ClashKind::Above => super::clash::Test::Above { distance: self.clearance_mm.max(0.0) / 1000.0 },
            // a rule on one element does not look at pairs
            ClashKind::Measure => super::clash::Test::Hard { tolerance: 0.0 },
            // a must-rule counts what is inside, it does not look at pairs
            ClashKind::Must => super::clash::Test::Hard { tolerance: 0.0 },
            // room to work is looked at from the device, see `collab::free`
            ClashKind::Free => super::clash::Test::Hard { tolerance: 0.0 },
        }
    }

    /// How far classes `a` and `b` may cross by the tolerances of their pair (metres), where
    /// one is given for them, either way round.
    fn pair_tolerance(&self, a: &str, b: &str) -> Option<f32> {
        self.pair_tolerances.split(';').find_map(|part| {
            let (pair, mm) = part.split_once('=')?;
            let (x, y) = pair.split_once(" x ").or_else(|| pair.split_once('×'))?;
            let fits = (matches(x, a) && matches(y, b)) || (matches(x, b) && matches(y, a));
            fits.then(|| mm.trim().replace(',', ".").parse::<f32>().ok()).flatten().map(|mm| mm.max(0.0) / 1000.0)
        })
    }

    /// Whether an element of this name is one a sight-line test wants seen.
    fn takes_sight_name(&self, name: &str) -> bool {
        let wanted: Vec<&str> = self.sight_names.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        wanted.is_empty() || wanted.iter().any(|pattern| matches(pattern, name))
    }

    /// Whether a wall of this type or name has its openings tested by a frame test.
    fn takes_frame_wall(&self, name: &str) -> bool {
        let wanted: Vec<&str> = self.frame_walls.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        wanted.is_empty() || wanted.iter().any(|pattern| matches(pattern, name))
    }

    /// Whether a storey of this name is in the test's scope.
    fn takes_storey(&self, storey: &str) -> bool {
        let wanted: Vec<&str> = self.storeys.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        wanted.is_empty() || wanted.iter().any(|pattern| matches(pattern, storey))
    }

    /// Whether both sides take the same elements: each pair is then tested once.
    fn within(&self) -> bool {
        self.a == self.b
    }
}

pub use crate::app::kinds::validator::rules::Discipline;

pub use crate::app::kinds::validator::rules::SelectionSet;


pub use crate::app::kinds::validator::rules::Condition;

pub use crate::app::kinds::validator::rules::ClassRule;

pub use crate::app::kinds::validator::rules::ClassDef;

pub use crate::app::kinds::validator::rules::Classification;

#[easy_ext::ext(ClassificationExt)]
pub impl Classification {
    /// A classification from its own file (JSON), to share one between projects.
    fn read(text: &str) -> Result<Classification, String> {
        serde_json::from_str(text).map_err(|e| format!("classification: {e}"))
    }

    fn write(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// A start in NL-SfB (the element method of '91, two digits), walls, floors and roofs
    /// outside and inside apart: by the IFC class, and for walls by whether they are external.
    fn nl_sfb() -> Classification {
        let rule = |classes: &[&str], conditions: &[(&str, &str)]| ClassRule {
            take: Selector::classes(classes),
            conditions: conditions.iter().map(|&(property, value)| Condition { property: property.into(), value: value.into() }).collect(),
        };
        let class = |code: &str, name: &str, colour: [u8; 3], rules: Vec<ClassRule>| ClassDef { code: code.into(), name: name.into(), colour: Some(colour), rules };
        Classification {
            name: "NL-SfB".into(),
            all: false,
            classes: vec![
                class("16", "Funderingsconstructies", [120, 90, 60], vec![rule(&["IfcFooting"], &[])]),
                class("17", "Paalfunderingen", [90, 70, 50], vec![rule(&["IfcPile"], &[])]),
                class("21", "Buitenwanden", [200, 80, 60], vec![rule(&["IfcWall*"], &[("IsExternal", "true|.t.|1|yes|ja")]), rule(&["IfcCurtainWall"], &[])]),
                class("22", "Binnenwanden", [230, 160, 120], vec![rule(&["IfcWall*"], &[])]),
                class("13", "Vloeren op grondslag", [150, 150, 110], vec![rule(&["IfcSlab"], &[("PredefinedType", "BASESLAB")])]),
                class("27", "Daken", [90, 120, 170], vec![rule(&["IfcRoof"], &[]), rule(&["IfcSlab"], &[("PredefinedType", "ROOF")])]),
                class("23", "Vloeren", [170, 170, 170], vec![rule(&["IfcSlab"], &[])]),
                class("24", "Trappen en hellingen", [160, 110, 170], vec![rule(&["IfcStair*", "IfcRamp*"], &[])]),
                class("28", "Hoofddraagconstructies", [60, 110, 160], vec![rule(&["IfcBeam", "IfcColumn", "IfcMember"], &[])]),
                class("31", "Buitenwandopeningen", [80, 170, 210], vec![rule(&["IfcWindow", "IfcDoor"], &[("IsExternal", "true|.t.|1|yes|ja")])]),
                class("32", "Binnenwandopeningen", [140, 200, 220], vec![rule(&["IfcDoor", "IfcWindow"], &[])]),
                class("34", "Balustrades en leuningen", [120, 120, 200], vec![rule(&["IfcRailing"], &[])]),
                class("4-", "Afwerkingen", [210, 200, 150], vec![rule(&["IfcCovering"], &[])]),
                class("5-", "Werktuigkundige installaties", [60, 160, 90], vec![rule(&["IfcPipe*", "IfcDuct*", "IfcFlow*", "IfcAirTerminal*", "IfcSanitaryTerminal*", "IfcValve*", "IfcPump*", "IfcFan*", "IfcTank*", "IfcEnergyConversionDevice*"], &[])]),
                class("6-", "Elektrotechnische installaties", [230, 190, 40], vec![rule(&["IfcCable*", "IfcLightFixture", "IfcOutlet", "IfcSwitchingDevice", "IfcUnitaryControlElement", "IfcSensor", "IfcController", "IfcElectric*"], &[])]),
                class("7-", "Vaste voorzieningen", [180, 130, 90], vec![rule(&["IfcFurnishingElement", "IfcSystemFurnitureElement"], &[])]),
                class("8-", "Losse inventaris", [200, 150, 110], vec![rule(&["IfcFurniture"], &[])]),
            ],
        }
    }
}

pub use crate::app::kinds::validator::rules::Others;

pub use crate::app::kinds::validator::rules::ViewRule;

pub use crate::app::kinds::validator::rules::RuleView;

pub use crate::app::kinds::validator::rules::{Amount, Takeoff};

pub use crate::app::kinds::validator::rules::{ClashComment, ClashMemo};

pub use crate::app::kinds::validator::rules::ClashRun;

pub use crate::app::kinds::validator::rules::InfoRule;

pub use crate::app::kinds::validator::rules::ValueCondition;

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A value with `*` as an XSD pattern: the stars any text, the rest as it is.
fn star_pattern(value: &str) -> String {
    value.split('*').map(xsd_escape).collect::<Vec<_>>().join(".*")
}

/// A text as it stands, for a pattern of XML Schema: what a pattern reads otherwise escaped.
fn xsd_escape(text: &str) -> String {
    text.chars().map(|c| if "\\.[]{}()+?*|^$-".contains(c) { format!("\\{c}") } else { c.to_string() }).collect()
}

pub use crate::app::kinds::validator::rules::RuleSet;

#[easy_ext::ext(RuleSetExt)]
pub impl RuleSet {
    /// The rule set's own rules as an IDS; none when no rule is on and complete.
    fn own_ids(&self) -> Option<String> {
        let rules: Vec<&InfoRule> = self.info_rules.iter().filter(|r| r.on && !r.class.trim().is_empty() && !r.property.trim().is_empty()).collect();
        if rules.is_empty() {
            return None;
        }
        let simple = |v: &str| format!("<simpleValue>{}</simpleValue>", xml(v));
        let pattern = |v: &str| format!("<xs:restriction base=\"xs:string\"><xs:pattern value=\"{}\"/></xs:restriction>", xml(v));
        let mut out = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ids xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns=\"http://standards.buildingsmart.org/IDS\"><info><title>{}</title></info><specifications>",
            xml(if self.name.is_empty() { "Rules" } else { &self.name })
        );
        for (k, r) in rules.iter().enumerate() {
            let name = if r.name.trim().is_empty() { format!("{} · {}", r.class.trim(), r.property.trim()) } else { r.name.trim().to_string() };
            let set = if r.set.trim().is_empty() { pattern(".*") } else { simple(r.set.trim()) };
            // the condition as the restriction an IDS has for it
            let number = |v: &str| v.trim().replace(',', ".");
            let bound = |facet: &str, v: &str| format!("<xs:{facet} value=\"{}\"/>", xml(&number(v)));
            let restrict = |inner: String| format!("<value><xs:restriction base=\"xs:double\">{inner}</xs:restriction></value>");
            let v = r.value.trim();
            let value = match r.condition {
                ValueCondition::Exists => String::new(),
                ValueCondition::Is => match v {
                    "" | "*" => String::new(),
                    v if v.contains('*') => format!("<value>{}</value>", pattern(&star_pattern(v))),
                    v => format!("<value>{}</value>", simple(v)),
                },
                ValueCondition::OneOf => {
                    let each: String = v.split(['|', ';']).map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("<xs:enumeration value=\"{}\"/>", xml(s))).collect();
                    if each.is_empty() { String::new() } else { format!("<value><xs:restriction base=\"xs:string\">{each}</xs:restriction></value>") }
                }
                ValueCondition::Contains if !v.is_empty() => format!("<value>{}</value>", pattern(&format!(".*{}.*", xsd_escape(v)))),
                ValueCondition::StartsWith if !v.is_empty() => format!("<value>{}</value>", pattern(&format!("{}.*", xsd_escape(v)))),
                ValueCondition::AtLeast if !v.is_empty() => restrict(bound("minInclusive", v)),
                ValueCondition::AtMost if !v.is_empty() => restrict(bound("maxInclusive", v)),
                ValueCondition::Between => {
                    let (from, upto) = (v, r.upto.trim());
                    let inner = [(!from.is_empty()).then(|| bound("minInclusive", from)), (!upto.is_empty()).then(|| bound("maxInclusive", upto))].into_iter().flatten().collect::<String>();
                    if inner.is_empty() { String::new() } else { restrict(inner) }
                }
                ValueCondition::Contains | ValueCondition::StartsWith | ValueCondition::AtLeast | ValueCondition::AtMost => String::new(),
            };
            out += &format!(
                "<specification name=\"{}\" ifcVersion=\"IFC2X3 IFC4 IFC4X3_ADD2\" identifier=\"OWN-{}\"><applicability minOccurs=\"0\" maxOccurs=\"unbounded\"><entity><name>{}</name></entity></applicability><requirements><property cardinality=\"required\"><propertySet>{set}</propertySet><baseName>{}</baseName>{value}</property></requirements></specification>",
                xml(&name),
                k + 1,
                simple(&r.class.trim().to_ascii_uppercase()),
                simple(r.property.trim()),
            );
        }
        Some(out + "</specifications></ids>\n")
    }

    /// Whether discipline `a` is tested against `b` in the matrix (either way round).
    fn in_matrix(&self, a: &str, b: &str) -> bool {
        self.matrix.iter().any(|[x, y]| (x == a && y == b) || (x == b && y == a))
    }

    /// Ticks the pair of disciplines `a` and `b` in the matrix, or takes it out.
    fn toggle_matrix(&mut self, a: &str, b: &str) {
        if self.in_matrix(a, b) {
            self.matrix.retain(|[x, y]| !((x == a && y == b) || (x == b && y == a)));
        } else {
            self.matrix.push([a.to_string(), b.to_string()]);
        }
    }

    /// The columns of the matrix as drawn, left to right: the discipline (by its place) and the
    /// width of its column. The columns the project kept come first; the disciplines it does not
    /// name follow in their own order at the usual width.
    fn matrix_layout(&self) -> Vec<(usize, f32)> {
        let mut out: Vec<(usize, f32)> = Vec::new();
        for c in &self.matrix_columns {
            if let Some(k) = self.disciplines.iter().position(|d| d.name == c.discipline).filter(|k| !out.iter().any(|(o, _)| o == k)) {
                out.push((k, if c.width > 0.0 { c.width.clamp(MATRIX_MIN_WIDTH, MATRIX_MAX_WIDTH) } else { MATRIX_WIDTH }));
            }
        }
        for k in 0..self.disciplines.len() {
            if !out.iter().any(|(o, _)| *o == k) {
                out.push((k, MATRIX_WIDTH));
            }
        }
        out
    }

    /// Keeps the layout as it is drawn now, so a change to it is a change to something kept.
    fn keep_matrix_layout(&mut self, layout: Vec<(usize, f32)>) {
        self.matrix_columns = layout.into_iter().map(|(k, width)| crate::app::kinds::validator::rules::MatrixColumn { discipline: self.disciplines[k].name.clone(), width }).collect();
    }

    /// Moves the column of discipline `k` `by` places to the left (negative) or right; it stops at
    /// the ends. Returns whether it moved.
    fn move_matrix_column(&mut self, k: usize, by: i32) -> bool {
        let mut layout = self.matrix_layout();
        let Some(from) = layout.iter().position(|(o, _)| *o == k) else { return false };
        let to = (from as i64 + i64::from(by)).clamp(0, layout.len() as i64 - 1) as usize;
        if to == from {
            return false;
        }
        let column = layout.remove(from);
        layout.insert(to, column);
        self.keep_matrix_layout(layout);
        true
    }

    /// Gives the column of discipline `k` this width (pixels), kept between the least and the most.
    fn set_matrix_width(&mut self, k: usize, width: f32) {
        if !width.is_finite() || k >= self.disciplines.len() {
            return;
        }
        let mut layout = self.matrix_layout();
        if let Some(column) = layout.iter_mut().find(|(o, _)| *o == k) {
            column.1 = width.clamp(MATRIX_MIN_WIDTH, MATRIX_MAX_WIDTH);
        }
        self.keep_matrix_layout(layout);
    }

    /// Whether the pair of the row of discipline `row` and the column of discipline `column` is
    /// drawn there: a pair is drawn once, in the row of the discipline that comes later.
    fn matrix_cell_shown(&self, row: usize, column: usize) -> bool {
        column <= row
    }

    /// The clash tests to run: those of the list that are on, then one for each pair of the
    /// matrix, in the order of the disciplines.
    fn clash_rules(&self) -> Vec<ClashRule> {
        let mut rules: Vec<ClashRule> = self.clashes.iter().filter(|r| r.on).cloned().collect();
        for (i, a) in self.disciplines.iter().enumerate() {
            for b in &self.disciplines[i..] {
                if !self.in_matrix(&a.name, &b.name) {
                    continue;
                }
                let name = if a.name == b.name { a.name.clone() } else { format!("{} × {}", a.name, b.name) };
                rules.push(ClashRule { name, a: a.take.clone(), b: b.take.clone(), tolerance_mm: self.matrix_tolerance_mm, between_models: self.matrix_between_models, ..ClashRule::default() });
            }
        }
        rules
    }

    /// The rule sets the app comes with: `dutch` gives their names and descriptions in Dutch.
    fn built_in(dutch: bool) -> Vec<RuleSet> {
        let t = |nl: &str, en: &str| if dutch { nl.to_string() } else { en.to_string() };
        let rule = |name: String, a: &[&str], b: &[&str], kind: ClashKind| ClashRule { name, a: Selector::classes(a), b: Selector::classes(b), kind, ..ClashRule::default() };
        // coordination is between the models of the disciplines
        let between = |rule: ClashRule| ClashRule { between_models: true, ..rule };
        vec![
            RuleSet {
                name: t("Modelkwaliteit", "Model quality"),
                description: t(
                    "De modelcontroles, en elementen die los hangen of ver van het model liggen.",
                    "The model checks, and elements that hang loose or lie far from the model.",
                ),
                clashes: vec![rule(t("Alle elementen onderling", "All elements with each other"), &[], &[], ClashKind::Hard)],
                ..RuleSet::default()
            },
            RuleSet {
                name: t("NL BIM Basis ILS", "NL BIM Basis ILS"),
                description: t(
                    "De IDS van de BIM basis ILS: bouwlagen, proxy's, NL-SfB, dragend, buiten en materialen.",
                    "The IDS of the BIM basis ILS: storeys, proxies, NL-SfB, load bearing, external and materials.",
                ),
                // (only what is ticked runs: the model checks are those of Model quality)
                model_checks: false,
                ids: vec![builtin_ids("builtin:nl-bim-basis-ils")],
                ..RuleSet::default()
            },
            RuleSet {
                name: t("RVB BIM-norm 1.1", "RVB BIM norm 1.1"),
                description: t(
                    "De IDS van de BIM-norm van het Rijksvastgoedbedrijf: projectgegevens, bouwlagen, classificatie en eigenschappen.",
                    "The IDS of the BIM norm of the Rijksvastgoedbedrijf: project data, storeys, classification and properties.",
                ),
                model_checks: false,
                ids: vec![builtin_ids("builtin:rvb-bim-norm")],
                ..RuleSet::default()
            },
            RuleSet {
                name: t("Coördinatie constructie en installaties", "Coordination of structure and services"),
                description: t("Installaties door de constructie, constructie onderling en vrije ruimte rond leidingen.", "Services through the structure, the structure with itself, and clearance around pipes and ducts."),
                model_checks: false,
                clashes: vec![
                    between(rule(t("Constructie tegen installaties", "Structure against services"), &STRUCTURE, &SERVICES, ClashKind::Hard)),
                    between(rule(t("Constructie onderling", "Structure with itself"), &STRUCTURE, &STRUCTURE, ClashKind::Hard)),
                    between(rule(t("Installaties onderling", "Services with each other"), &SERVICES, &SERVICES, ClashKind::Hard)),
                    ClashRule { on: false, ..rule(t("Vrije ruimte rond installaties", "Clearance around services"), &SERVICES, &STRUCTURE, ClashKind::Clearance) },
                ],
                disciplines: vec![
                    Discipline { name: t("Bouwkundig", "Architecture"), take: Selector::classes(&ARCHITECTURE) },
                    Discipline { name: t("Constructie", "Structure"), take: Selector::classes(&STRUCTURE) },
                    Discipline { name: t("Installaties", "Services"), take: Selector::classes(&SERVICES) },
                ],
                matrix: vec![[t("Bouwkundig", "Architecture"), t("Installaties", "Services")]],
                ..RuleSet::default()
            },
            // the values are those commonly asked of new buildings in the Netherlands; a project
            // checks them against the rules that hold for it and sets its own
            RuleSet {
                name: t("Toegankelijkheid", "Accessibility"),
                description: t(
                    "Deuren breed en hoog genoeg, lage drempels, hellingen niet te steil, een draaicirkel in elke ruimte en vrije ruimte bij elke deur. Richtwaarden: stel ze in op wat voor het project geldt.",
                    "Doors wide and high enough, low thresholds, ramps not too steep, a turning circle in each room and free space at each door. Guide values: set them to what holds for the project.",
                ),
                model_checks: false,
                rooms: RoomRules { on: true, room_height: 0.0, escape_distance: 0.0, compartment_area: 0.0, ..RoomRules::default() },
                ..RuleSet::default()
            },
            RuleSet {
                name: t("Vluchten en brand", "Escape and fire"),
                description: t(
                    "De loopafstand van elk punt van een ruimte naar een uitgang van de bouwlaag, de vloer per brandcompartiment, deuren en openingen in brandscheidingen, en of vluchtborden te zien zijn. Richtwaarden: stel ze in op wat voor het project geldt.",
                    "The walk from each point of a room to a way out of its storey, the floor per fire compartment, doors and openings in fire separations, and whether escape route signs are in sight. Guide values: set them to what holds for the project.",
                ),
                model_checks: false,
                rooms: RoomRules { on: true, room_height: 0.0, turning_circle: 0.0, door_space: 0.0, ..RoomRules::default() },
                clashes: vec![ClashRule {
                    kind: ClashKind::Sight,
                    sight_names: "*vlucht*, *nooduitgang*, *exit*, *emergency*".into(),
                    ..rule(t("Vluchtwegaanduiding zichtbaar", "Escape route signs in sight"), &[], &[], ClashKind::Sight)
                }],
                ..RuleSet::default()
            },
            RuleSet {
                name: t("Woning: ruimtes", "Dwelling: rooms"),
                description: t(
                    "Vrije hoogte van ruimtes, deurmaten, drempels, loopafstand en draaicirkel, met de waarden die voor een nieuwe woning gebruikelijk zijn. Richtwaarden: stel ze in op wat voor het project geldt.",
                    "Free height of rooms, door sizes, thresholds, walk to a way out and turning circle, with the values usual for a new dwelling. Guide values: set them to what holds for the project.",
                ),
                model_checks: false,
                rooms: RoomRules { on: true, compartment_area: 500.0, ..RoomRules::default() },
                ..RuleSet::default()
            },
            RuleSet {
                name: t("Hulpstaal rond kozijnen", "Steel around frames"),
                description: t(
                    "Per raam en deur in een wand van sandwichpanelen: een stijl links en rechts, een latei erboven en onder een raam een onderregel, binnen 250 mm van het kozijn. Leg het architectmodel en het constructiemodel samen open.",
                    "Per window and door in a wall of sandwich panels: a post left and right, a lintel above and below a window a sill member, within 250 mm of the frame. Open the architect's and the structural model together.",
                ),
                model_checks: false,
                clashes: vec![ClashRule {
                    name: t("Stalen omranding van kozijnen", "Steel around frames"),
                    a: Selector { layers: OPENINGS.iter().map(|s| s.to_string()).collect(), ..Selector::default() },
                    b: Selector { layers: STEEL.iter().map(|s| s.to_string()).collect(), ..Selector::default() },
                    kind: ClashKind::Frame,
                    frame_reach_mm: 250.0,
                    frame_walls: "*sandwich*".into(),
                    ..ClashRule::default()
                }],
                ..RuleSet::default()
            },
            // the app's own test of the BIM basis ILS, beside the IDS of it: it also reads the
            // file name and the heights of the storeys, which an IDS cannot
            RuleSet {
                name: t("BIM basis ILS: profiel", "BIM basis ILS: profile"),
                description: t(
                    "De eigen controle van de app op de BIM basis ILS: bestandsnaam, bouwlagen en hun hoogtes, NL-SfB, materiaal, dragend, buiten, brandwerendheid en proxy's.",
                    "The app's own test of the BIM basis ILS: file name, storeys and their heights, NL-SfB, material, load bearing, external, fire rating and proxies.",
                ),
                model_checks: false,
                ils: true,
                ..RuleSet::default()
            },
        ]
    }

    /// Reads a rule set file; the paths of its IDS files are taken from where it lies.
    fn read(path: &Path) -> Result<RuleSet, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut set: RuleSet = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {e}", path.display()))?;
        let folder = path.parent().unwrap_or(Path::new("."));
        for ids in &mut set.ids {
            if ids.is_relative() && !is_builtin(ids) {
                *ids = folder.join(&*ids);
            }
        }
        if set.name.trim().is_empty() {
            set.name = path.file_stem().map(|s| s.to_string_lossy().trim_end_matches(".rules").to_string()).unwrap_or_default();
        }
        Ok(set)
    }

    /// Writes the rule set to a file; IDS files beside or under it are named from there.
    fn write(&self, path: &Path) -> Result<(), String> {
        let folder = path.parent().unwrap_or(Path::new("."));
        let mut set = self.clone();
        for ids in &mut set.ids {
            if let Ok(inside) = ids.strip_prefix(folder) {
                *ids = inside.to_path_buf();
            }
        }
        let text = serde_json::to_string_pretty(&set).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

pub use crate::app::kinds::validator::rules::RoomRules;

/// How wide a column of the matrix is by default, at the least and at the most (pixels).
pub const MATRIX_WIDTH: f32 = 32.0;
pub const MATRIX_MIN_WIDTH: f32 = 20.0;
pub const MATRIX_MAX_WIDTH: f32 = 120.0;

pub const STRUCTURE: [&str; 9] = ["IfcBeam", "IfcColumn", "IfcSlab", "IfcWall*", "IfcFooting", "IfcPile", "IfcMember", "IfcPlate", "IfcStair*"];
pub const SERVICES: [&str; 12] = ["IfcDuct*", "IfcPipe*", "IfcCable*", "IfcFlow*", "IfcDistribution*", "IfcAirTerminal*", "IfcValve*", "IfcPump*", "IfcFan*", "IfcTank*", "IfcSanitaryTerminal*", "IfcEnergyConversionDevice*"];
pub const ARCHITECTURE: [&str; 9] = ["IfcDoor", "IfcWindow", "IfcCovering", "IfcCurtainWall", "IfcRailing", "IfcRoof", "IfcRamp*", "IfcFurnishingElement", "IfcFurniture"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_fits_as_a_whole_with_stars_question_marks_and_choices() {
        assert!(fits("21*", "21.12 Buitenwand"));
        assert!(!fits("21*", "121"));
        assert!(fits("ifcwall*", "IfcWallStandardCase"));
        assert!(fits("2?", "22") && !fits("2?", "221"));
        assert!(fits("*kalkzand*", "Wand 175 mm Kalkzandsteen"));
        assert!(fits("true|.t.|1", ".T.") && fits("true|.t.|1", "True") && !fits("true|.t.|1", "false"));
        assert!(fits("", "anything") && fits("*", ""));
        assert!(!fits("a", ""));
    }

    #[test]
    fn a_classification_goes_to_its_file_and_back() {
        let nl = Classification::nl_sfb();
        assert!(nl.classes.iter().any(|c| c.code == "21") && nl.classes.iter().all(|c| !c.rules.is_empty()));
        let back = Classification::read(&nl.write()).unwrap();
        assert_eq!(back, nl);
        // a rule set keeps them
        let set = RuleSet { classifications: vec![nl.clone()], ..RuleSet::default() };
        let text = serde_json::to_string(&set).unwrap();
        assert_eq!(serde_json::from_str::<RuleSet>(&text).unwrap().classifications, vec![nl]);
    }

    #[test]
    fn a_selector_takes_by_model_layer_and_class() {
        let all = Selector::default();
        assert!(all.is_all() && all.takes("a.ifc", "Walls", "IfcWall"));
        let walls = Selector::classes(&["IfcWall*", "IfcSlab"]);
        assert!(walls.takes("a.ifc", "x", "IfcWallStandardCase") && walls.takes("a.ifc", "x", "ifcslab") && !walls.takes("a.ifc", "x", "IfcBeam"));
        let model = Selector { models: vec!["constructie".into()], ..Selector::default() };
        assert!(model.takes("3070_Constructie.ifc", "x", "IfcBeam") && !model.takes("3070_installaties.ifc", "x", "IfcBeam"));
        assert!(matches("*terminal", "IfcAirTerminal") && !matches("*terminal", "IfcAirTerminalBox") && matches("*term*", "IfcAirTerminalBox"));
    }

    #[test]
    fn a_pattern_between_slashes_is_a_regular_expression() {
        for takes in [fits, matches] {
            assert!(takes(r"/^W-\d{3}$/", "w-012") && !takes(r"/^W-\d{3}$/", "W-12") && !takes(r"/^W-\d{3}$/", "XW-012"));
            // it finds a part, unless it is tied to the ends; its own bars are its own
            assert!(takes("/beton|staal/", "Prefab beton C30") && !takes("/beton|staal/", "Hout"));
        }
        assert_eq!(pattern_error(r"/^W-\d{3}$/"), None);
        assert_eq!(pattern_error("*(*"), None, "no expression");
        assert!(pattern_error("/(open/").is_some());
        assert!(!fits("/(open/", "(open"), "one that does not read takes nothing");
        // a single slash is text as any other
        assert!(matches("a/b", "x a/b y"));
        // of an element with two classes, either
        let key = crate::classify::key_of("Ours");
        assert!(value_matches(&key, "41*", "21 Walls; 41 Finish") && !value_matches("Name", "41*", "21 Walls; 41 Finish"));
    }

    #[test]
    fn a_rule_set_reads_back_from_its_file_with_its_ids_beside_it() {
        let folder = std::env::temp_dir().join(format!("o3v-rules-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("project.rules.json");
        let mut set = RuleSet::built_in(false).remove(3);
        set.ids = vec![folder.join("agreements.ids")];
        set.write(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"agreements.ids\""), "{text}");
        assert_eq!(RuleSet::read(&path).unwrap(), set);
        // a file that says little gets the rest as it is by default
        std::fs::write(&path, "{\"clashes\": [{\"name\": \"All\"}]}").unwrap();
        let little = RuleSet::read(&path).unwrap();
        assert_eq!((little.name.as_str(), little.model_checks, little.clashes[0].tolerance_mm, little.clashes[0].on), ("project", true, 2.0, true));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_norms_come_with_the_app_and_check_ifc_4_3_too() {
        let sets = RuleSet::built_in(true);
        let named: Vec<&Path> = sets.iter().flat_map(|s| &s.ids).map(PathBuf::as_path).collect();
        assert_eq!(named.len(), 2);
        for ids in named {
            let text = ids_text(ids).unwrap();
            assert!(text.contains("<specification") && !text.contains("ifcVersion=\"IFC2X3 IFC4\""), "{}", ids.display());
            assert!(!ids_name(ids).is_empty());
        }
        // only Model quality runs the model checks: what is not ticked stays out
        assert_eq!(sets.iter().filter(|s| s.model_checks).map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Modelkwaliteit"]);
        // a rule set naming one keeps the name as it is, not taken from beside the file
        let folder = std::env::temp_dir().join(format!("o3v-norms-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("rvb.rules.json");
        sets[2].write(&path).unwrap();
        assert_eq!(RuleSet::read(&path).unwrap().ids, sets[2].ids);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_matrix_makes_a_test_for_each_pair_ticked() {
        let mut set = RuleSet::built_in(false).remove(3);
        let tests = |set: &RuleSet| set.clash_rules().into_iter().map(|r| r.name).collect::<Vec<_>>();
        // the list's tests that are on, then the matrix
        assert_eq!(tests(&set), ["Structure against services", "Structure with itself", "Services with each other", "Architecture × Services"]);
        set.toggle_matrix("Services", "Architecture");
        set.toggle_matrix("Structure", "Structure");
        set.matrix_tolerance_mm = 10.0;
        let rules = set.clash_rules();
        assert_eq!(rules.last().map(|r| (r.name.as_str(), r.within(), r.tolerance_mm, r.between_models)), Some(("Structure", true, 10.0, true)));
        assert!(!set.in_matrix("Architecture", "Services") && set.in_matrix("Structure", "Structure"));
        // the matrix goes with the file
        let folder = std::env::temp_dir().join(format!("o3v-matrix-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("m.rules.json");
        set.write(&path).unwrap();
        assert_eq!(RuleSet::read(&path).unwrap(), set);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_test_has_tolerances_per_pair_of_classes_and_a_scope_of_storeys() {
        let rule = ClashRule { pair_tolerances: "IfcPipe* x IfcWall* = 25; IfcCovering × IfcDuct*=40,5".into(), storeys: "00*, 01 eerste".into(), ..ClashRule::default() };
        assert_eq!(rule.pair_tolerance("IfcWallStandardCase", "IfcPipeSegment"), Some(0.025));
        assert_eq!(rule.pair_tolerance("IfcCovering", "IfcDuctFitting"), Some(0.0405));
        assert_eq!(rule.pair_tolerance("IfcBeam", "IfcPipeSegment"), None);
        assert!(rule.takes_storey("00 begane grond") && rule.takes_storey("01 eerste verdieping") && !rule.takes_storey("02 dak"));
        assert!(ClashRule::default().takes_storey("anything"));
    }

    #[test]
    fn own_rules_become_an_ids() {
        let mut set = RuleSet { name: "Project".into(), ..RuleSet::default() };
        assert_eq!(set.own_ids(), None);
        set.info_rules = vec![
            InfoRule { class: "IfcWall".into(), set: "Pset_WallCommon".into(), property: "FireRating".into(), value: "60".into(), ..InfoRule::default() },
            InfoRule { class: "IfcDoor".into(), property: "Reference".into(), value: "D-*".into(), ..InfoRule::default() },
            InfoRule { class: "IfcSlab".into(), property: "LoadBearing".into(), on: false, ..InfoRule::default() },
            InfoRule { class: "IfcBeam".into(), ..InfoRule::default() },
        ];
        let ids = set.own_ids().unwrap();
        assert_eq!(ids.matches("<specification ").count(), 2, "{ids}");
        assert!(ids.contains("<simpleValue>IFCWALL</simpleValue>") && ids.contains("<propertySet><simpleValue>Pset_WallCommon</simpleValue></propertySet>") && ids.contains("<value><simpleValue>60</simpleValue></value>"), "{ids}");
        assert!(ids.contains("<xs:pattern value=\"D\\-.*\"/>") && ids.contains("<xs:pattern value=\".*\"/>"), "{ids}");
    }

    fn four() -> RuleSet {
        let mut set = RuleSet::default();
        set.disciplines = ["A", "B", "C", "D"].iter().map(|n| crate::app::kinds::validator::rules::Discipline { name: n.to_string(), take: Selector::default() }).collect();
        set
    }

    #[test]
    fn the_columns_of_the_matrix_move_and_widen_and_stay_in_the_project() {
        let mut set = four();
        let order = |s: &RuleSet| s.matrix_layout().iter().map(|(k, _)| *k).collect::<Vec<_>>();
        // nothing kept: the disciplines' own order at the usual width
        assert_eq!(set.matrix_layout(), [(0, 32.0), (1, 32.0), (2, 32.0), (3, 32.0)]);
        // D three places to the left: it is first, the others after it as they were
        assert!(set.move_matrix_column(3, -3));
        assert_eq!(order(&set), [3, 0, 1, 2]);
        // A to the right, one place: past B
        assert!(set.move_matrix_column(0, 1));
        assert_eq!(order(&set), [3, 1, 0, 2]);
        // at the ends it stays
        assert!(!set.move_matrix_column(3, -1) && !set.move_matrix_column(2, 1));
        assert_eq!(order(&set), [3, 1, 0, 2]);
        // widths are kept between 20 and 120, the rest at 32
        set.set_matrix_width(1, 48.0);
        set.set_matrix_width(2, 500.0);
        set.set_matrix_width(0, 3.0);
        assert_eq!(set.matrix_layout(), [(3, 32.0), (1, 48.0), (0, 20.0), (2, 120.0)]);
        // kept with the rule set, in a file
        let back: RuleSet = serde_json::from_str(&serde_json::to_string(&set).unwrap()).unwrap();
        assert_eq!(back.matrix_layout(), set.matrix_layout());
        // a rule set from before has none: the usual layout
        let old: RuleSet = serde_json::from_str(r#"{"name":"old"}"#).unwrap();
        assert!(old.matrix_columns.is_empty());
    }

    #[test]
    fn a_discipline_added_or_gone_does_not_break_the_columns_and_a_pair_is_drawn_once() {
        let mut set = four();
        set.move_matrix_column(3, -3);
        // a column that names a discipline that is gone is left out, one that is new follows
        set.matrix_columns.push(crate::app::kinds::validator::rules::MatrixColumn { discipline: "Gone".into(), width: 60.0 });
        set.disciplines.push(crate::app::kinds::validator::rules::Discipline { name: "E".into(), take: Selector::default() });
        assert_eq!(set.matrix_layout().iter().map(|(k, _)| *k).collect::<Vec<_>>(), [3, 0, 1, 2, 4]);
        // a column named twice counts once
        set.matrix_columns.push(set.matrix_columns[0].clone());
        assert_eq!(set.matrix_layout().len(), 5);
        // the pair of B (1) and D (3) is drawn in the row of D under the column of B, nowhere else
        let drawn: Vec<(usize, usize)> = (0..4).flat_map(|r| (0..4).map(move |c| (r, c))).filter(|&(r, c)| set.matrix_cell_shown(r, c) && [r, c].contains(&1) && [r, c].contains(&3)).collect();
        assert_eq!(drawn, [(3, 1)]);
    }

    #[test]
    fn the_built_in_rule_sets_have_names_in_both_languages() {
        let (nl, en) = (RuleSet::built_in(true), RuleSet::built_in(false));
        assert_eq!(nl.len(), en.len());
        assert!(nl.iter().chain(&en).all(|s| !s.name.is_empty() && !s.description.is_empty()));
        assert!(en[3].clashes.iter().all(|c| !c.name.is_empty()) && en[3].clashes[1].within() && en[3].clashes[1].between_models && !en[0].clashes[0].between_models);
    }
}
