use crate::app::kinds::validator::state::Side;
use crate::app::kinds::validator::rules::Takeoff;
use openaec_ui::Language;
use std::collections::HashMap;
use std::sync::Arc;

/// What the panel keeps of it.
#[derive(Debug, Default)]
pub struct State {
    /// The properties to choose from (the first: none), for the model with this id.
    pub keys: Vec<Key>,
    pub keys_for: Option<(u64, Language)>,
    /// The property coloured by, its values, and the colour of each element.
    pub colour_by: String,
    pub legend: Vec<LegendRow>,
    pub painted: Arc<HashMap<u64, [u8; 3]>>,
    /// Those colours are those of an issue's viewpoint: what it does not name looks as it does.
    pub of_viewpoint: bool,
    pub set_name: String,
    /// The takeoff being set up.
    pub draft: Takeoff,
    /// The amount the bars beside its settings are of.
    pub bars_of: crate::app::kinds::validator::rules::Amount,
}

impl State {
    /// The properties to choose from are worked out again (a classification came or went).
    pub fn forget_keys(&mut self) {
        self.keys_for = None;
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    ColourBy(Key),
    /// The elements of a value of the legend: selected.
    LegendPick(usize),
    /// A value of the legend kept as a set.
    LegendSet(usize),
    SetName(String),
    /// The selection kept as a set under the name typed.
    SaveSet,
    /// A set: selected (0), shown alone (1) or hidden (2).
    ApplySet(usize, u8),
    RemoveSet(usize),
    TakeoffName(String),
    TakeoffSide(Side),
    TakeoffFilter(Key),
    TakeoffValue(String),
    TakeoffGroup(usize, Key),
    /// The property whose values become columns, and what is summed under them.
    TakeoffAcross(Key),
    TakeoffShows(crate::app::kinds::validator::rules::Amount),
    /// The amount the bars of the takeoff are of.
    TakeoffBars(crate::app::kinds::validator::rules::Amount),
    MakeTakeoff,
    KeepTakeoff,
    RunTakeoff(usize),
    RemoveTakeoff(usize),
}

/// A property to colour, filter or group by, as a list to choose from shows it; the empty key
/// is none.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub key: String,
    pub label: String,
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A value of the property coloured by: its colour and its elements.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendRow {
    pub value: String,
    pub color: [u8; 3],
    pub ids: Vec<u64>,
}
