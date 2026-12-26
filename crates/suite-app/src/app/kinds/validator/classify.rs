#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Side;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::inform::Key;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rule_views::Pick;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::Severity;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::collections::HashMap;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::path::PathBuf;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::{Arc, Mutex};

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the tab keeps.
#[derive(Debug, Default)]
pub struct State {
    pub picked: usize,
    pub open: Option<usize>,
    /// Counts every change of the classifications, so the elements are sorted again.
    pub generation: u64,
    /// The elements sorted per classification: for which model, change and rule set.
    pub sorted: Mutex<HashMap<String, (u64, u64, usize, Sorted)>>,
    /// The classes the lists of clashes and findings are held to, as codes (`2*`); empty: all.
    pub filter: String,
    /// The elements of those classes, for which model, change, rule set and filter.
    pub filtered: Mutex<Option<((u64, u64, usize, String), Arc<std::collections::HashSet<u64>>)>>,
    /// The classifications and class pairs of a project that was opened, until they are put in
    /// the rule set in use.
    pub pending: Option<Adopting>,
}

/// What a project that was opened brings of the rule set: put in the rule set in use by name.
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Default)]
pub struct Adopting {
    pub classifications: Vec<crate::app::kinds::validator::rules::Classification>,
    pub matrix: Vec<crate::app::kinds::validator::rules::ClassPair>,
    pub selection_sets: Vec<crate::app::kinds::validator::rules::SelectionSet>,
    pub takeoffs: Vec<crate::app::kinds::validator::rules::Takeoff>,
    pub views: Vec<crate::app::kinds::validator::rules::RuleView>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    /// Which classification of the rule set the tab shows.
    Pick(usize),
    New,
    /// The NL-SfB start added.
    Example,
    Remove,
    Name(String),
    /// A class opened to edit, or none.
    Open(Option<usize>),
    AddClass,
    RemoveClass(usize),
    /// A class a place up (-1) or down (1): the first class that takes an element wins.
    MoveClass(usize, i32),
    /// Whether every class that takes an element counts.
    All(bool),
    /// The classes the lists of clashes and findings are held to.
    Filter(String),
    Code(usize, String),
    ClassName(usize, String),
    Colour(usize, Pick<Option<[u8; 3]>>),
    AddRule(usize),
    RemoveRule(usize, usize),
    RuleSide(usize, usize, Side),
    AddCondition(usize, usize),
    RemoveCondition(usize, usize, usize),
    ConditionKey(usize, usize, usize, Key),
    ConditionValue(usize, usize, usize, String),
    /// The elements of a class selected (none: those no class takes).
    Select(Option<usize>),
    /// The model coloured by the classification, in its classes' colours.
    ColourBy,
    Import,
    Imported(Option<PathBuf>),
    Export,
    Exported(Option<PathBuf>),
    /// A pair of the matrix of classes added for the classification shown, or one of the
    /// rule set's pairs changed.
    AddPair,
    RemovePair(usize),
    PairA(usize, String),
    PairB(usize, String),
    PairTolerance(usize, Pick<u32>),
    PairSeverity(usize, Pick<Severity>),
    PairAccept(usize, bool),
    PairOn(usize, bool),
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// Per element, the classes that took it and the rule of each that did, in the order of the
/// classes: one, unless the classification lets every class count.
pub type Sorted = Arc<HashMap<u64, Vec<(usize, usize)>>>;
