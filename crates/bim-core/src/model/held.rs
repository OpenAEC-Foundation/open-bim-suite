//! An element as a model holds it: copies of the model share it until one of them puts another in
//! its place, so a copy (a step to take back) costs a pointer for an element, not the element.

use crate::element::Element;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub(super) struct Held(Arc<Element>);

impl Held {
    pub(super) fn new(element: Element) -> Self {
        Self(Arc::new(element))
    }

    /// The element itself: copied only when another model holds it too.
    pub(super) fn take(self) -> Element {
        Arc::try_unwrap(self.0).unwrap_or_else(|shared| (*shared).clone())
    }

    #[cfg(test)]
    pub(super) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::ops::Deref for Held {
    type Target = Element;

    fn deref(&self) -> &Element {
        &self.0
    }
}

impl PartialEq for Held {
    // (one element held twice is the same without a look inside)
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl Serialize for Held {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Held {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Element::deserialize(d).map(Self::new)
    }
}
