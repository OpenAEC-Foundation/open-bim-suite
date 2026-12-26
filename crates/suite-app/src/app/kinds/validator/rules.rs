#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use serde::{Deserialize, Serialize};
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::path::PathBuf;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleSet {
    pub name: String,
    pub description: String,
    /// IDS files, as paths beside the rule set's file or absolute.
    pub ids: Vec<PathBuf>,
    /// The built-in model checks: project, spatial structure, GlobalIds, units, proxies, materials.
    pub model_checks: bool,
    /// The BIM basis ILS profile: file name, storeys, NL-SfB, load bearing, external, fire rating.
    pub ils: bool,
    /// The pattern storey names must fit for the ILS profile; empty: the profile's own.
    pub storey_pattern: String,
    pub clashes: Vec<ClashRule>,
    /// The disciplines of the matrix, and which of them are tested against which: each pair by
    /// the names of its two disciplines, a discipline against itself too.
    pub disciplines: Vec<Discipline>,
    pub matrix: Vec<[String; 2]>,
    /// How far the elements of the matrix may cross (millimetres), and whether a pair of the
    /// matrix is only tested between models.
    pub matrix_tolerance_mm: f32,
    pub matrix_between_models: bool,
    /// The columns of the matrix as the project has them: in this order, each with its width
    /// (pixels). A discipline not named here follows the ones that are, in its own order, at the
    /// usual width; a name that is no discipline is left out.
    pub matrix_columns: Vec<MatrixColumn>,
    /// The most clashes a run keeps: one that finds as many stops there.
    pub clash_limit: usize,
    pub selection_sets: Vec<SelectionSet>,
    pub takeoffs: Vec<Takeoff>,
    /// Views made of rules: what to hide, colour and make see-through.
    pub views: Vec<RuleView>,
    /// The project's own classifications of its elements, by rules.
    pub classifications: Vec<Classification>,
    /// The matrix of classes: pairs of classes tested against each other.
    pub class_matrix: Vec<ClassPair>,
    /// The clashes of the last run, with what was decided on them: the next run takes the
    /// decisions over and tells what is new and what is solved. And the runs so far.
    pub clash_memory: Vec<ClashMemo>,
    pub clash_runs: Vec<ClashRun>,
    /// The project's own rules on properties.
    pub info_rules: Vec<InfoRule>,
    /// Whether the clash tests run again when a model changes.
    pub auto_rerun: bool,
    /// The room checks: what they ask, in the units the rules give them.
    pub rooms: RoomRules,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for RuleSet {
    fn default() -> Self {
        RuleSet {
            name: String::new(),
            description: String::new(),
            ids: Vec::new(),
            model_checks: true,
            ils: false,
            storey_pattern: String::new(),
            clashes: Vec::new(),
            disciplines: Vec::new(),
            matrix: Vec::new(),
            matrix_tolerance_mm: 2.0,
            matrix_between_models: true,
            matrix_columns: Vec::new(),
            clash_limit: 5000,
            selection_sets: Vec::new(),
            takeoffs: Vec::new(),
            views: Vec::new(),
            classifications: Vec::new(),
            class_matrix: Vec::new(),
            clash_memory: Vec::new(),
            clash_runs: Vec::new(),
            info_rules: Vec::new(),
            auto_rerun: false,
            rooms: RoomRules::default(),
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a clash test looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClashKind {
    /// Elements that cross.
    #[default]
    Hard,
    /// Elements that come too near.
    Clearance,
    /// Elements that have to be seen (signs, or what a camera watches from: the camera) with
    /// something standing in the line of sight to them.
    Sight,
    /// Openings (the first side) that lack steel (the second side) around them: a post at each
    /// side, a lintel above and, a window, a sill member below.
    Frame,
    /// The first side lies above the second, within the clearance distance asked: a pipe over a
    /// switch cabinet. (Below: the sides the other way round.)
    Above,
    /// A rule on one element: what the first side's elements measure (volume, area, height)
    /// has to stay within the bounds. The second side is not used.
    Measure,
    /// A rule that something has to be there: each element of the first side (a room) has to
    /// hold, of the elements of the second side (a smoke detector), a count or a sum of their
    /// measure within the bounds ("at least one per room").
    Must,
    /// Room to work at a device (the first side): the space before it or behind it, or both,
    /// as wide and high as it is and as deep as the clearance, has to be free of the second side.
    Free,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A clash as the rule set remembers it from the last run: the two elements by the keys they
/// keep from one version of a model to the next, what was decided on it, and what it was called.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClashMemo {
    pub key: String,
    /// open, accepted or rejected.
    pub decision: String,
    pub rule: String,
    pub a: String,
    pub b: String,
    /// Where it is (metres): an element modelled anew has another key, but its clash is still
    /// between elements of the same names in the same place.
    pub at: [f32; 3],
    /// Who it is for, and what was said of it.
    pub assigned: String,
    pub note: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A clash test: the elements of `a` against those of `b`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClashRule {
    pub name: String,
    pub a: Selector,
    pub b: Selector,
    pub kind: ClashKind,
    /// How far elements may cross (millimetres).
    pub tolerance_mm: f32,
    /// How near elements may come (millimetres), for a clearance test.
    pub clearance_mm: f32,
    /// Whether the test runs with the rule set.
    pub on: bool,
    /// Only between models: with several models open, the elements of one model are not tested
    /// against each other (the parts of one supplier's assembly touch by design).
    pub between_models: bool,
    /// Only the elements of these storeys, by name (`00*, 01*`; several with a comma between;
    /// empty: all). An element is of the highest storey that begins at or under its foot.
    pub storeys: String,
    /// Only the elements whose property `property` has the value `value` (`*` at an end
    /// stands for anything); no property: all.
    pub property: String,
    pub value: String,
    /// How far two classes may cross, where that is more than the test allows:
    /// `IfcPipe* x IfcWall* = 25; IfcCovering x IfcDuct* = 40` (millimetres).
    pub pair_tolerances: String,
    /// A sight-line test: from how far the element has to be seen (metres), and the share of
    /// the places looked from that may be without sight of it (percent).
    pub sight_m: f32,
    pub sight_blocked_pct: f32,
    /// A sight-line test: only the elements whose name fits one of these have to be seen
    /// (`*exit*, *vlucht*`; several with a comma between; empty: all the first side takes).
    pub sight_names: String,
    /// A frame test: how far steel may stand from the edge of the opening (millimetres), and
    /// the walls whose openings are tested, by their type or name (`*sandwich*`; empty: all).
    pub frame_reach_mm: f32,
    pub frame_walls: String,
    /// A test for room to work: the space before and the one behind both have to be free,
    /// not only one of them.
    pub both_sides: bool,
    /// A measure test: what is measured of each element of the first side, and the bounds it
    /// has to stay within (0: not asked): metres cubed, squared or plain, as the measure says.
    pub measure: Measure,
    pub bound_min: f32,
    pub bound_max: f32,
    /// Elements both sides leave out, as an expression of terms (`class:IfcWall* & !name:*buiten*;
    /// layer:Temp*`: `;` between alternatives (or), `&` between terms (and), `!` for not); see
    /// `collab::except`. Empty: none.
    pub except: String,
    /// How much its clashes weigh, and whether they are agreed to as they are found.
    pub severity: Severity,
    pub accept: bool,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a test measures of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Measure {
    /// The volume its mesh holds.
    #[default]
    Volume,
    /// The area of all its faces.
    Area,
    /// The height of its box.
    Height,
    /// How many elements (of the second side, inside each of the first side's).
    Count,
    /// The way it looks: the bearing of its largest upright face, in degrees from the model's
    /// north, clockwise.
    Orientation,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for ClashRule {
    fn default() -> Self {
        ClashRule { name: String::new(), a: Selector::default(), b: Selector::default(), kind: ClashKind::Hard, tolerance_mm: 2.0, clearance_mm: 50.0, on: true, between_models: false, storeys: String::new(), property: String::new(), value: String::new(), pair_tolerances: String::new(), sight_m: 20.0, sight_blocked_pct: 50.0, sight_names: String::new(), frame_reach_mm: 250.0, frame_walls: String::new(), both_sides: false, measure: Measure::Volume, bound_min: 0.0, bound_max: 0.0, except: String::new(), severity: Severity::Moderate, accept: false }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A discipline of the project: what it is called and which elements are its own (its model, its
/// layers or its classes).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Discipline {
    pub name: String,
    pub take: Selector,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A column of the discipline matrix: whose it is, and how wide it is drawn.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatrixColumn {
    pub discipline: String,
    pub width: f32,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A set of elements kept under a name: those of a selection, by the keys they keep from one
/// version of a model to the next (GlobalId, else the file's own id), or those whose property
/// `property` has the value `value` (`*` at an end stands for anything).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SelectionSet {
    pub name: String,
    pub keys: Vec<String>,
    pub property: String,
    pub value: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// An information takeoff: which elements (what they are, and a property with a value when
/// `property` is set), grouped by up to two properties, with how many there are and their
/// length, area and volume.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Takeoff {
    pub name: String,
    pub take: Selector,
    pub property: String,
    pub value: String,
    /// The properties the rows are grouped by; none: a row for each element.
    pub group_by: Vec<String>,
    /// A property whose values each get a column, with `shows` summed for every row and value;
    /// empty: the columns are the number and the quantities.
    pub across: String,
    pub shows: Amount,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the cells of a takeoff with a property across say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Amount {
    #[default]
    Count,
    Length,
    Area,
    Volume,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A view made of rules, kept to look at the models for one purpose (the structure in colours,
/// what has no fire rating, the services alone): every element as the first of its rules that
/// takes it says, the others as `others` says.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleView {
    pub name: String,
    pub rules: Vec<ViewRule>,
    pub others: Others,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A classification the project agrees on (NL-SfB, its own): every element of every model in
/// the first class one of whose rules takes it, whatever its file calls it. Nothing is written
/// into the files; the class is a property the Validator reads.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Classification {
    pub name: String,
    pub classes: Vec<ClassDef>,
    /// Every class that takes an element is one of its classes, not only the first.
    pub all: bool,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A pair of the matrix of classes: the elements of the classes whose code fits `a` (`5*`, a
/// group of classes) against those that fit `b`, in classification `classification`, how far
/// they may cross, how much a clash weighs, and whether its clashes are agreed to at once (an
/// electrical box in a wall).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassPair {
    pub classification: String,
    pub a: String,
    pub b: String,
    pub tolerance_mm: f32,
    pub severity: Severity,
    pub accept: bool,
    pub on: bool,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl RuleSet {
    /// Takes in the classifications and pairs of the matrix of a project: a classification of the
    /// same name is replaced, a new one added; a pair of the same classification and sides the same.
    pub fn adopt_classes(&mut self, classifications: Vec<Classification>, matrix: Vec<ClassPair>) {
        for c in classifications {
            match self.classifications.iter_mut().find(|own| own.name == c.name) {
                Some(own) => *own = c,
                None => self.classifications.push(c),
            }
        }
        for pair in matrix {
            match self.class_matrix.iter_mut().find(|own| (&own.classification, &own.a, &own.b) == (&pair.classification, &pair.a, &pair.b)) {
                Some(own) => *own = pair,
                None => self.class_matrix.push(pair),
            }
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl RuleSet {
    /// Takes in what a project brings: the classes as `adopt_classes`, and each selection set,
    /// takeoff and view by its name (one of the same name is replaced, a new one added).
    pub fn adopt_project(&mut self, adopting: crate::app::kinds::validator::classify::Adopting) {
        fn by_name<T>(own: &mut Vec<T>, new: Vec<T>, name: impl Fn(&T) -> &str) {
            for item in new {
                match own.iter().position(|o| name(o) == name(&item)) {
                    Some(at) => own[at] = item,
                    None => own.push(item),
                }
            }
        }
        self.adopt_classes(adopting.classifications, adopting.matrix);
        by_name(&mut self.selection_sets, adopting.selection_sets, |s| &s.name);
        by_name(&mut self.takeoffs, adopting.takeoffs, |t| &t.name);
        by_name(&mut self.views, adopting.views, |v| &v.name);
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for ClassPair {
    fn default() -> Self {
        ClassPair { classification: String::new(), a: String::new(), b: String::new(), tolerance_mm: 2.0, severity: Severity::Moderate, accept: false, on: true }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl ClassPair {
    /// What its test is called: `NL-SfB: 5* × 2*`.
    pub fn name(&self) -> String {
        format!("{}: {} × {}", self.classification, self.a.trim(), self.b.trim())
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A run of the clash tests: when, how many clashes it found, how many of them the run before
/// did not have, how many of that run's it no longer found, and how many are not accepted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClashRun {
    pub date: String,
    pub total: usize,
    pub new: usize,
    pub resolved: usize,
    pub open: usize,
    /// How many are open per test (a pair of disciplines of the matrix is a test).
    pub per_test: Vec<(String, usize)>,
    /// The models it was run on: the name of each file and when it was last written.
    pub models: Vec<(String, String)>,
    /// The tests of the rule set that ran (none: a run of before this was kept), and, when it
    /// ran together with others, the names of all of them: only runs of the same ones compare.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<String>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule of the project's own on what its elements say: the elements of a class have a
/// property, with a value when one is asked. The rules are checked as an IDS made of them
/// ([`RuleSet::own_ids`]), so they hold for every model the IDS check reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InfoRule {
    pub name: String,
    /// The IFC class its elements are of (`IfcWall`).
    pub class: String,
    /// The property set (empty: any) and the property.
    pub set: String,
    pub property: String,
    /// The value asked: empty for any, a text for that value, with `*` for a pattern.
    pub value: String,
    pub on: bool,
    /// What the value has to be ([`ValueCondition`]); `value` is what it is held to, `upto` the
    /// upper bound of a range.
    pub condition: ValueCondition,
    pub upto: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What an own rule asks of its property's value. The rules are written as an IDS, so each is
/// one of the restrictions an IDS has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ValueCondition {
    /// The value typed, or any value when nothing is typed (`*` in it for a pattern).
    #[default]
    Is,
    /// Present, whatever its value.
    Exists,
    /// One of a few values, apart by `|` or `;`.
    OneOf,
    /// Has the text in it.
    Contains,
    /// Begins with the text.
    StartsWith,
    /// A number at least, at most, or between two (both included).
    AtLeast,
    AtMost,
    Between,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl ValueCondition {
    pub const ALL: [ValueCondition; 8] = [ValueCondition::Exists, ValueCondition::Is, ValueCondition::OneOf, ValueCondition::Contains, ValueCondition::StartsWith, ValueCondition::AtLeast, ValueCondition::AtMost, ValueCondition::Between];
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for InfoRule {
    fn default() -> Self {
        InfoRule { name: String::new(), class: "IfcWall".into(), set: String::new(), property: String::new(), value: String::new(), on: true, condition: ValueCondition::Is, upto: String::new() }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the checks of rooms, doors, escape routes and fire separations ask. The values are those
/// the Dutch building regulations ask of a dwelling or a building of most uses; a project sets
/// its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomRules {
    pub on: bool,
    /// The least free height of a room (metres).
    pub room_height: f32,
    /// The least free width and height of a door (metres).
    pub door_width: f32,
    pub door_height: f32,
    /// The longest walk from a point of a room to a way out of its storey: a door to outside or
    /// a stair (metres).
    pub escape_distance: f32,
    /// The highest threshold of a door (metres), the steepest ramp (the run for a rise of one)
    /// and the circle a wheelchair turns in, that each room has to hold (metres).
    pub threshold: f32,
    pub ramp_run: f32,
    pub turning_circle: f32,
    /// (Each of these: 0 for not asked.)
    /// The circle that fits at each side of a door, to open it from a wheelchair (metres; 0: not
    /// asked), and the most floor rooms may have together through doors that do not hold back
    /// fire (square metres; 0: not asked).
    pub door_space: f32,
    pub compartment_area: f32,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for RoomRules {
    fn default() -> Self {
        RoomRules { on: false, room_height: 2.6, door_width: 0.85, door_height: 2.3, escape_distance: 30.0, threshold: 0.02, ramp_run: 12.0, turning_circle: 1.5, door_space: 1.5, compartment_area: 1000.0 }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// Which elements a clash test takes: those of the models, layers and classes named. An empty
/// list takes all; a name matches when the model's, layer's or class's name holds it, in any
/// case, and `*` at an end stands for anything (`IfcWall*`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Selector {
    pub models: Vec<String>,
    pub layers: Vec<String>,
    pub classes: Vec<String>,
    /// Elements whose name fits one of these (`*exit*`): a sign has no class of its own.
    pub names: Vec<String>,
    /// The name of an earlier test of the rule set: the side takes only the elements that
    /// test found clashing (either side of its clashes), whatever else it says. A test that
    /// comes after the one it names, or a name that is none, takes nothing.
    pub found_by: String,
    /// For a test of the moment, not kept in a file: only these elements, and all but these
    /// (both sorted, so a large class is looked through fast).
    #[serde(skip)]
    pub only: Vec<u64>,
    #[serde(skip)]
    pub except: Vec<u64>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// How much a clash of a test weighs, to sort out what comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    #[default]
    Moderate,
    Low,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule of a view: the elements it takes (what they are, and a property with a value when
/// `property` is set, `*` at an end for anything), hidden or shown in a colour (none: their own)
/// and as see-through as `transparency` says (per cent).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewRule {
    pub take: Selector,
    pub property: String,
    pub value: String,
    pub hide: bool,
    pub colour: Option<[u8; 3]>,
    pub transparency: u8,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a view does with the elements none of its rules takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Others {
    /// Shown as they are.
    #[default]
    AsTheyAre,
    /// Grey and see-through, for the context.
    SeeThrough,
    Hidden,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A class of a classification: its code, its name, the colour it is shown in, and the rules
/// that put elements in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassDef {
    pub code: String,
    pub name: String,
    pub colour: Option<[u8; 3]>,
    pub rules: Vec<ClassRule>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl ClassDef {
    /// The class as its elements say it: its code and its name.
    pub fn label(&self) -> String {
        match (self.code.trim(), self.name.trim()) {
            ("", name) => name.to_string(),
            (code, "") => code.to_string(),
            (code, name) => format!("{code} {name}"),
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule that puts elements in a class: those `take` takes (their IFC class, model or layer)
/// whose conditions all hold.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassRule {
    pub take: Selector,
    pub conditions: Vec<Condition>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A condition of a classification rule: property `property` of the element (a key as the
/// Colours tab lists them: model, layer, class, type or a property of the element) fits `value`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Condition {
    pub property: String,
    pub value: String,
}
