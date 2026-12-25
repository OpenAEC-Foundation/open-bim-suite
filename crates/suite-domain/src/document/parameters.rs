//! The properties the project asks of every element of a kind: a name, and the class it is asked
//! of. What an element answers is a property of its own ([`bim_core::Element::facts`]).

use super::Document;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub class: String,
    pub name: String,
}

impl Document {
    /// The names asked of elements of `class`, in their order.
    pub fn parameters_of<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.parameters.iter().filter(move |p| p.class == class).map(|p| p.name.as_str())
    }

    pub fn asks(&self, class: &str, name: &str) -> bool {
        self.parameters_of(class).any(|n| n == name)
    }

    /// Asks `name` of every element of `class`, or no more.
    pub fn ask(&mut self, class: &str, name: &str, on: bool) {
        let name = name.trim();
        if name.is_empty() || self.asks(class, name) == on {
            return;
        }
        if on {
            self.parameters.push(Parameter { class: class.to_string(), name: name.to_string() });
        } else {
            self.parameters.retain(|p| p.class != class || p.name != name);
        }
    }

    pub(super) fn parameters_value(&self) -> Value {
        self.parameters.iter().map(|p| json!([p.class, p.name])).collect::<Vec<_>>().into()
    }

    pub(super) fn parameters_from(&mut self, root: &Value) {
        for asked in root["parameters"].as_array().into_iter().flatten() {
            if let (Some(class), Some(name)) = (asked[0].as_str(), asked[1].as_str()) {
                self.ask(class, name, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_is_asked_of_a_class_and_kept_with_the_project() {
        let mut doc = Document::default();
        doc.ask("IfcWall", " Supplier ", true);
        doc.ask("IfcWall", "Supplier", true);
        doc.ask("IfcDoor", "Lock", true);
        doc.ask("IfcDoor", "", true);
        assert_eq!(doc.parameters_of("IfcWall").collect::<Vec<_>>(), ["Supplier"]);
        let nodes: Vec<(String, Value)> = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        let mut back = Document::default();
        back.adopt_ifcx(&nodes);
        assert_eq!(back.parameters, doc.parameters);
        let kept = doc.annotations();
        doc.ask("IfcWall", "Supplier", false);
        assert!(!doc.asks("IfcWall", "Supplier") && !doc.annotations_are(&kept));
        doc.set_annotations(&kept);
        assert!(doc.asks("IfcWall", "Supplier"));
    }
}
