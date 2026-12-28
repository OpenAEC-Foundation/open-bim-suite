//! What a house style carries to another project besides itself: the drawing standard with the
//! office's pens, line styles and text styles, and the hatch standard with the hatch it gives
//! each material.
//!
//! In a project these stand in the project's own drawing standard and library, and its house
//! style names them; the style carries them when it is kept for other projects or saved as a file
//! of its own. The project that takes the style takes them out of it again.

use super::HouseStyle;
use crate::drawing::Standard;
use crate::standard::{HatchStandard, MaterialHatch};
use crate::{Library, LibraryError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The standards of an office, each none where it has none of its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Carried {
    /// In a file as the nodes a project's file has of it ([`crate::drawing::nodes`]).
    #[serde(default, with = "nodes", skip_serializing_if = "Option::is_none")]
    pub drawing: Option<Standard>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hatches: Option<Hatches>,
}

/// A hatch standard whole: itself, and the materials that name a hatch under it, by their key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hatches {
    pub standard: HatchStandard,
    #[serde(default)]
    pub materials: BTreeMap<String, MaterialHatch>,
}

mod nodes {
    use super::Standard;
    use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(standard: &Option<Standard>, to: S) -> Result<S::Ok, S::Error> {
        standard.as_ref().map(crate::drawing::nodes).serialize(to)
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(from: D) -> Result<Option<Standard>, D::Error> {
        let Some(nodes) = Option::<Vec<serde_json::Value>>::deserialize(from)? else { return Ok(None) };
        let read = crate::drawing::read(&serde_json::json!({ "data": nodes })).map_err(D::Error::custom)?;
        Ok(read.into_iter().next())
    }
}

impl Hatches {
    /// The hatch standard of `library` with this key; none when it has none such.
    pub fn of(library: &Library, key: &str) -> Option<Self> {
        let standard = library.hatch_standards.iter().find(|s| s.key == key)?;
        let materials = library.materials.iter().filter_map(|m| Some((m.key.clone(), m.hatches.get(key)?.clone()))).collect();
        Some(Self { standard: HatchStandard { chosen: false, ..standard.clone() }, materials })
    }

    /// Whether `library` hatches its materials by this standard as it stands here. A material
    /// the library does not have says nothing.
    pub fn held(&self, library: &Library) -> bool {
        let key = &self.standard.key;
        library.hatch_standards.iter().any(|s| s.key == *key && HatchStandard { chosen: false, ..s.clone() } == self.standard) && library.materials.iter().all(|m| m.hatches.get(key) == self.materials.get(&m.key))
    }

    /// Gives `library` this standard, in place of the one it has under the same key, and its
    /// materials the hatches it gives them. Which standard is chosen stays.
    pub fn give(self, library: &mut Library) {
        let key = self.standard.key.clone();
        for m in &mut library.materials {
            match self.materials.get(&m.key) {
                Some(hatch) => m.hatches.insert(key.clone(), hatch.clone()),
                None => m.hatches.remove(&key),
            };
        }
        match library.hatch_standards.iter_mut().find(|s| s.key == key) {
            Some(own) => *own = HatchStandard { chosen: own.chosen, ..self.standard },
            None => library.hatch_standards.push(self.standard),
        }
    }
}

impl Carried {
    /// Whether its standards hold together.
    pub fn check(&self) -> Result<(), LibraryError> {
        if let Some(standard) = &self.drawing {
            standard.check()?;
        }
        if let Some(hatches) = &self.hatches {
            hatches.standard.check()?;
            hatches.materials.values().try_for_each(MaterialHatch::check)?;
        }
        Ok(())
    }

    /// Whether a project draws and hatches as it says.
    pub fn held(&self, standard: &Standard, library: &Library) -> bool {
        self.drawing.as_ref().is_none_or(|own| own.clone().brought_up() == *standard) && self.hatches.as_ref().is_none_or(|own| own.held(library))
    }
}

impl HouseStyle {
    /// The style with what it names of a project whole: the drawing standard, and the hatch
    /// standard where it names one.
    pub fn carrying(&self, standard: &Standard, library: &Library) -> Self {
        let hatches = self.hatch_standard.as_ref().and_then(|key| Hatches::of(library, key));
        Self { standard: standard.key.clone(), carried: Some(Box::new(Carried { drawing: Some(standard.clone()), hatches })), ..self.clone() }
    }

    /// The style by itself, and what it carried.
    pub fn apart(mut self) -> (Self, Carried) {
        let carried = self.carried.take().map(|c| *c).unwrap_or_default();
        (self, carried)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Names;

    #[test]
    fn a_style_takes_the_pens_and_the_hatches_of_its_office_along_in_a_file() {
        let mut library = Library::starter();
        let key = library.copy_hatch_standard("nen47", Names::same("Office")).unwrap();
        let own = MaterialHatch { cut: Some("nen47-1".into()), from: 50.0, ..MaterialHatch::default() };
        library.set_material_hatch("timber", &key, Some(own.clone())).unwrap();
        let mut standard = Standard::netherlands();
        standard.pens[0].width = 0.15;
        standard.text_styles[0].height = 2.2;
        let style = HouseStyle { hatch_standard: Some(key.clone()), ..HouseStyle::starter() };
        // written and read again it is whole
        let whole = style.carrying(&standard, &library);
        let read = super::super::read(&super::super::file(&whole, "office.ifcx", "", "2026-01-01T00:00:00Z")).unwrap().remove(0);
        assert_eq!(read, whole);
        let (alone, carried) = read.apart();
        assert_eq!(alone, style);
        assert!(carried.held(&standard, &library));
        // another project draws otherwise until it takes them
        let mut other = Library::starter();
        assert!(!carried.held(&Standard::netherlands(), &library) && !carried.held(&standard, &other));
        let chosen = other.hatch_standard().unwrap().key.clone();
        carried.hatches.clone().unwrap().give(&mut other);
        assert!(carried.held(&standard, &other));
        assert_eq!((other.material("timber").unwrap().hatches.get(&key), other.hatch_standard().unwrap().key.as_str()), (Some(&own), chosen.as_str()));
        // a hatch the project gave a material since is another
        other.set_material_hatch("concrete", &key, Some(own)).unwrap();
        assert!(!carried.held(&standard, &other));
    }

    #[test]
    fn a_style_that_carries_nothing_is_written_as_it_was_and_a_bad_standard_is_refused() {
        let style = HouseStyle::starter();
        assert!(serde_json::to_value(&style).unwrap().get("carried").is_none());
        let mut standard = Standard::netherlands();
        standard.pens[0].width = -1.0;
        assert!(style.carrying(&standard, &Library::starter()).check().is_err());
    }
}
