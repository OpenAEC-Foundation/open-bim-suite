//! What the file of an element says of it besides its shape (see [`IfcFacts`]), found by its id
//! in the scene however many models are open.
//!
//! [`IfcFacts`]: crate::loaders::ifc_facts::IfcFacts

use crate::app::App;
use crate::loaders::ifc_facts::{Facts, IfcFacts};
use crate::model::Model;
use std::sync::Arc;

/// Where the facts of the elements of the scene are read: the scene, which numbers them, and the
/// files as they were opened. Its own, so that it can be asked while the document is changed.
#[derive(Clone, Default)]
pub struct FactsSource {
    scene: Option<Arc<Model>>,
    files: Vec<Arc<Model>>,
}

impl FactsSource {
    /// The facts of the file element `id` came from, and its id there.
    fn file(&self, id: u64) -> Option<(&IfcFacts, u32)> {
        let scene = self.scene.as_ref()?;
        let key = scene.element_key(id);
        let from = self.files.get(key.model as usize).unwrap_or(scene);
        Some((from.project.facts.as_deref()?, u32::try_from(key.source).ok()?))
    }

    /// The attributes, type, property sets, quantities, classes and whole of element `id` as its
    /// IFC file gives them; empty for an element of another kind of file.
    pub fn of(&self, id: u64) -> Vec<Facts> {
        self.file(id).map(|(facts, source)| facts.of(source)).unwrap_or_default()
    }

    /// The classes the IFC file of element `id` gives it: the system and the class.
    pub fn classes(&self, id: u64) -> Vec<(String, String)> {
        self.file(id).map(|(facts, source)| facts.classes_of(source)).unwrap_or_default()
    }

    /// The groups, systems and zones the IFC file of element `id` puts it in, by their names.
    pub fn groups(&self, id: u64) -> Vec<String> {
        self.file(id).map(|(facts, source)| facts.groups_of(source)).unwrap_or_default()
    }

    /// The value of the property `name` (or `Set.Property`) of element `id` in its IFC file.
    pub fn property(&self, id: u64, name: &str) -> Option<String> {
        self.file(id).and_then(|(facts, source)| facts.property(source, name))
    }
}

impl App {
    /// Where the facts of the elements shown are read.
    pub fn facts_source(&self) -> FactsSource {
        FactsSource { scene: self.model.clone(), files: self.models.iter().map(|entry| entry.model.clone()).collect() }
    }

    /// What the IFC file of element `id` says of it (see [`FactsSource::of`]).
    pub fn element_facts(&self, id: u64) -> Vec<Facts> {
        self.facts_source().of(id)
    }
}
