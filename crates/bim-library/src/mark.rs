//! The mark of a type: the short text an office gives a type to point at it from a drawing, a
//! schedule or an order ("W-01"), beside the name the type has.
//!
//! It is an aspect of the type ([`crate::aspect::Kind::Mark`]), so every kind of type has it the
//! same way and a file from before it reads as it did. It needs no source and no day, as the
//! property sets of a type's own ([`crate::sets`]).

use crate::aspect::{Aspect, Kind, Origin};
use crate::{Library, LibraryError};
use serde_json::Value;
use std::collections::BTreeMap;

/// The mark an aspect of [`Kind::Mark`] holds, as it was typed; none for another aspect or one
/// that says nothing.
pub fn of(aspect: &Aspect) -> Option<&str> {
    aspect.properties.get("mark").filter(|_| aspect.kind == Kind::Mark)?.as_str().filter(|mark| !mark.trim().is_empty())
}

/// The marks on the nodes of a file or a project (`nodes`), without the blanks around them, by the
/// path of their type.
pub fn in_nodes<'a>(nodes: impl IntoIterator<Item = &'a Value>) -> BTreeMap<String, String> {
    let attribute = Kind::Mark.attribute();
    let read = |node: &Value| {
        let path = node.get("path")?.as_str()?;
        let aspect = Aspect::read(path, Kind::Mark, node.get("attributes")?.get(&attribute)?).ok()?;
        Some((path.to_string(), of(&aspect)?.trim().to_string()))
    };
    nodes.into_iter().filter_map(read).collect()
}

impl Library {
    /// The mark of the type at `item` ([`crate::link::LinkKind::path`]), as it was typed.
    pub fn mark(&self, item: &str) -> Option<&str> {
        self.aspect(item, Kind::Mark).and_then(of)
    }

    /// Gives the type at `item` its mark; a blank one takes it away. Refused when the library has
    /// no such item.
    pub fn set_mark(&mut self, item: &str, mark: &str) -> Result<(), LibraryError> {
        if mark.trim().is_empty() {
            self.remove_aspect(item, Kind::Mark);
            return Ok(());
        }
        self.set_aspect(Aspect { item: item.into(), kind: Kind::Mark, origin: Origin::default(), properties: BTreeMap::from([("mark".to_string(), Value::from(mark))]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkKind;

    #[test]
    fn a_type_of_every_kind_keeps_its_mark_through_a_file() {
        let mut library = Library::starter();
        let items: Vec<String> = LinkKind::ALL.into_iter().map(|kind| kind.path(&library.ids(kind)[0])).collect();
        for (n, item) in items.iter().enumerate() {
            library.set_mark(item, &format!(" T-{n} ")).unwrap();
        }
        let file = crate::ifcx::file(&library, "test", "test", "2026-12-28T00:00:00Z");
        let read = crate::ifcx::read(&file).expect("the file reads");
        assert_eq!(read.aspects.len(), items.len());
        // the nodes say the same without the library, without the blanks around it
        let nodes = crate::ifcx::nodes(&library);
        let marks = in_nodes(&nodes);
        assert_eq!(marks.len(), items.len());
        for (n, item) in items.iter().enumerate() {
            assert_eq!((read.mark(item), marks.get(item)), (Some(format!(" T-{n} ").as_str()), Some(&format!("T-{n}"))), "{item}");
        }
        // no source and no day are asked, and none is written
        let node = nodes.iter().find_map(|n| n["attributes"].get("openaec::aspect::mark")).expect("the attribute");
        assert_eq!(node.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), Some(vec!["mark".to_string()]));
    }

    #[test]
    fn a_file_without_marks_reads_as_it_did_and_a_blank_mark_is_none() {
        let mut library = Library::starter();
        let before = library.clone();
        let read = crate::ifcx::read(&crate::ifcx::file(&library, "test", "test", "2026-12-28T00:00:00Z")).expect("the file reads");
        assert!(read.aspects.is_empty() && in_nodes(&crate::ifcx::nodes(&library)).is_empty());
        let item = LinkKind::Object.path(&library.ids(LinkKind::Object)[0]);
        library.set_mark(&item, "O-1").unwrap();
        library.set_mark(&item, "  ").unwrap();
        assert_eq!((library.mark(&item), &library), (None, &before));
        assert!(library.set_mark("no-such-node", "X").is_err());
        assert_eq!(library, before);
    }

    #[test]
    fn a_copy_starts_without_the_mark_and_a_mark_breaks_no_link() {
        let general = Library::starter();
        let mut library = Library::starter();
        library.link_all(crate::link::GENERAL, &general);
        let id = library.buildups[0].id.clone();
        let (item, other) = (LinkKind::BuildUp.path(&id), LinkKind::BuildUp.path(&library.buildups[1].id));
        library.set_mark(&item, "W-01").unwrap();
        // the type itself is as the general library has it: it follows that library still
        let link = library.link_of(&id).expect("a link");
        assert_eq!(library.fingerprint(LinkKind::BuildUp, &id).as_ref(), Some(&link.state));
        library.copy_aspects(&item, &other);
        assert_eq!((library.mark(&item), library.mark(&other)), (Some("W-01"), None));
        // taken over into another library it goes along
        let mut project = Library::starter();
        project.take_aspects(&library, &item, &item);
        assert_eq!(project.mark(&item), Some("W-01"));
        library.remove_type(LinkKind::BuildUp, &id);
        assert!(library.aspects.is_empty(), "it goes with its type");
    }
}
