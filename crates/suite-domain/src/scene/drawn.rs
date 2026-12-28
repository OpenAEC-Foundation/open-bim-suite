//! The properties of elements drawn in a legend or drafting view, as the file gives them.

use openaec_ui::Language;
use std::collections::HashMap;
use std::sync::Arc;

/// A label or a value: a word of the viewer in Dutch and English, or one the file writes.
#[derive(Debug, Clone, PartialEq)]
pub enum Word {
    Both(&'static str, &'static str),
    /// The same, as a file the viewer saved has it.
    Pair(String, String),
    Own(String),
}

impl Word {
    pub fn text(&self, l: Language) -> String {
        match self {
            Word::Both(dutch, english) => l.text(dutch, english).to_string(),
            Word::Pair(dutch, english) => if l == Language::Dutch { dutch } else { english }.clone(),
            Word::Own(own) => own.clone(),
        }
    }
}

impl From<String> for Word {
    fn from(own: String) -> Self {
        Word::Own(own)
    }
}

impl From<&str> for Word {
    fn from(own: &str) -> Self {
        Word::Own(own.to_string())
    }
}

/// Properties that belong together, under their title: an element's own, those of its line
/// style, of its type, its parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub title: Word,
    pub rows: Vec<(Word, Word)>,
}

/// The groups of every element drawn in a legend or drafting view, by its element in the file.
/// Elements of one style or type share its group.
pub type Drawn = HashMap<u64, Vec<Arc<Group>>>;
