#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::state::Side;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::inform::Key;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::Others;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::rules::RuleView;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::collections::HashMap;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::Arc;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the Colours tab keeps of its views.
#[derive(Debug, Default)]
pub struct State {
    /// The view being edited, and which of the rule set it is (none: a new one).
    pub draft: Option<RuleView>,
    pub editing: Option<usize>,
    /// The view shown now: which of the rule set (none while a draft or a remote's view shows),
    /// the view, the model its elements were sorted for, and per element the rule that takes it.
    pub shown: Option<usize>,
    pub view: Option<RuleView>,
    pub taken_for: Option<u64>,
    pub taken: Arc<HashMap<u64, usize>>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl State {
    /// The elements are sorted again by the rules of the view shown, the next time it is drawn
    /// (a property its rules read changed).
    pub fn forget_taken(&mut self) {
        self.taken_for = None;
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    /// A view of the rule set shown, or none.
    Show(Option<usize>),
    /// A view of the rule set to edit, or a new one (`None`).
    Edit(Option<usize>),
    Name(String),
    Others(Pick<Others>),
    RuleSide(usize, Side),
    RuleFilter(usize, Key),
    RuleValue(usize, String),
    RuleHide(usize, Pick<bool>),
    RuleColour(usize, Pick<Option<[u8; 3]>>),
    RuleTransparency(usize, Pick<u8>),
    AddRule,
    RemoveRule(usize),
    /// The view edited kept in the rule set (in its place, or as a new one).
    Keep,
    /// Editing stopped without keeping.
    Cancel,
    Remove(usize),
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A value in a list to choose from, with what the list shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick<T> {
    pub value: T,
    pub label: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl<T> Pick<T> {
    pub fn new(value: T, label: String) -> Self {
        Pick { value, label }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl<T> std::fmt::Display for Pick<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}
