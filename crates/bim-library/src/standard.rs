//! Hatch standards: the named sets that say how a material is hatched, and the hatch a material
//! names under each of them.
//!
//! A standard ([`HatchStandard`]) is a name with a stable key ("nen47", "openaec") and, where it
//! is one of the catalogue's sets, that set. A library has several and one of them is chosen: a
//! drawing hatches by the chosen one. An office or a project adds its own (ISO 128, a house
//! standard) as a copy of one it has, and switches between them. The hatches the standards of
//! other countries are known for are offered beside them ([`offered`]): a pattern by the kind of
//! material, drawn by the suite after its own reading of them.
//!
//! A material names its hatch per standard ([`MaterialHatch`], in [`Material::hatches`] by the
//! standard's key): the hatch of a cut through it, the hatch of a face of it that is seen, the
//! scale from which the hatch is drawn, and what is shown on a smaller drawing (its fill, or
//! nothing). A material that names nothing under a standard gets what its own sign gives: the
//! hatch of that sign in the standard's set ([`HatchStandard::usual`]), else the standard's
//! pattern for its kind of material ([`HatchStandard::drawing`]). In place of a hatch of the
//! catalogue it can have lines of its own under a standard ([`MaterialHatch::lines`]).
//!
//! Which of these patterns were checked against the figures of the standards themselves is in
//! `docs/library/hatches.md`: none were.

use crate::hatch::{self, Hatch, HatchSet};
use crate::material::{DrawingStandard, HatchPattern, Material, Names};
use crate::{uuid, Lang, LibraryError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The attribute of a standard's node with the standard itself.
pub const HATCH_STANDARD: &str = "openaec::hatchstandard";

/// A hatch standard: a named set of hatches that can be chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HatchStandard {
    /// Stable, lower case with hyphens ("nen47", "house").
    pub key: String,
    pub names: Names,
    /// The set of the catalogue a material's sign is looked up in when the material names no
    /// hatch under this standard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<HatchSet>,
    /// The standard whose pattern by the kind of material ([`crate::HatchKind::pattern`]) a cut
    /// has where neither the material nor the set gives it a hatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawing: Option<DrawingStandard>,
    /// The one a drawing hatches by: one of a library's standards.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chosen: bool,
}

/// What a drawing smaller than the scale a hatch is drawn from shows in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Below {
    /// The hatch's colour, else the material's.
    #[default]
    Fill,
    /// The paper.
    Nothing,
}

/// The hatch of a material under one standard.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MaterialHatch {
    /// The key of the hatch of a cut through it; none: its hatch kind's pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<String>,
    /// The key of the hatch of a face of it that is seen; none: no hatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    /// Lines of its own for a cut, in place of a hatch of the catalogue: the office's pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<HatchPattern>,
    /// Lines of its own for a face that is seen; their fill is not drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_lines: Option<HatchPattern>,
    /// The hatch is drawn on drawings at 1 : `from` and larger; 0: at every scale.
    #[serde(default)]
    pub from: f64,
    /// What a smaller drawing shows.
    #[serde(default)]
    pub below: Below,
}

impl HatchStandard {
    pub fn new(key: &str, names: Names, set: Option<HatchSet>) -> Self {
        Self { key: key.into(), names, set, drawing: None, chosen: false }
    }

    pub fn name(&self, lang: Lang) -> &str {
        self.names.get(lang)
    }

    /// The hatch `material` has under this standard when it names none: that of its own sign
    /// in this standard's set (a kind of material of another set gives the sign itself).
    pub fn usual(&self, material: &Material) -> Option<&'static Hatch> {
        let own = material.catalogue_hatch()?;
        match self.set {
            Some(set) if own.set == set => Some(own),
            Some(set) => hatch::sign(set, own.sign),
            None => None,
        }
    }

    /// The pattern a cut through `material` has where it gets no hatch of the catalogue: its own
    /// lines under this standard, else the standard's for its kind. None: neither is given.
    pub fn pattern(&self, material: &Material) -> Option<HatchPattern> {
        self.of(material).lines.or_else(|| self.drawing.map(|standard| material.hatch.pattern(standard)))
    }

    /// The hatch of `material` under this standard: what it names, else what its sign gives.
    pub fn of(&self, material: &Material) -> MaterialHatch {
        material.hatches.get(&self.key).cloned().unwrap_or_else(|| MaterialHatch { cut: self.usual(material).map(|h| h.key.clone()), ..MaterialHatch::default() })
    }

    /// Refused without a key or a name.
    pub fn check(&self) -> Result<(), LibraryError> {
        if self.key.trim().is_empty() {
            return Err(LibraryError::NoKey);
        }
        if Lang::ALL.iter().any(|lang| self.name(*lang).trim().is_empty()) {
            return Err(LibraryError::BadHatch("a name in every language".into()));
        }
        Ok(())
    }
}

impl MaterialHatch {
    /// The hatch of a cut, where it names one the catalogue has and has no lines of its own.
    pub fn cut_hatch(&self) -> Option<&'static Hatch> {
        self.cut.as_deref().filter(|_| self.lines.is_none()).and_then(hatch::hatch)
    }

    /// The hatch of a face seen, as [`MaterialHatch::cut_hatch`].
    pub fn face_hatch(&self) -> Option<&'static Hatch> {
        self.face.as_deref().filter(|_| self.face_lines.is_none()).and_then(hatch::hatch)
    }

    /// Whether a drawing at 1 : `scale` draws the hatch itself.
    pub fn drawn_at(&self, scale: f64) -> bool {
        self.from <= 0.0 || scale <= self.from + 1e-9
    }

    /// Refused when it names a hatch the catalogue lacks, a scale that is none or lines that
    /// could not be drawn.
    pub fn check(&self) -> Result<(), LibraryError> {
        for key in [&self.cut, &self.face].into_iter().flatten() {
            if hatch::hatch(key).is_none() {
                return Err(LibraryError::BadHatch(format!("a hatch of the catalogue, not \"{key}\"")));
            }
        }
        if !(self.from.is_finite() && self.from >= 0.0) {
            return Err(LibraryError::BadHatch("a scale of 0 or more".into()));
        }
        for own in [&self.lines, &self.face_lines].into_iter().flatten() {
            if !own.angle.is_finite() || !(own.spacing == 0.0 || (CLOSEST..=FURTHEST).contains(&own.spacing)) || !(own.pair == 0.0 || (own.pair > 0.0 && own.pair < own.spacing)) {
                return Err(LibraryError::BadHatch("lines 1 mm to 10 m apart, a pair closer than that".into()));
            }
        }
        Ok(())
    }
}

/// How close and how far apart the lines of a pattern may stand (metres on the model).
const CLOSEST: f64 = 0.001;
const FURTHEST: f64 = 10.0;

/// The standards of other countries a library can hatch by, which it holds once one is chosen
/// ([`crate::Library::choose_hatch_standard`]): their patterns by the kind of material, as the
/// suite draws them. They are schematic, not taken from the figures of those standards.
pub fn offered() -> Vec<HatchStandard> {
    let by = |key: &str, name: &str, drawing| HatchStandard { drawing: Some(drawing), ..HatchStandard::new(key, Names::same(name), None) };
    vec![by("iso128", "ISO 128", DrawingStandard::Iso128), by("din1356", "DIN 1356", DrawingStandard::Din1356), by("ansi", "ANSI", DrawingStandard::Ansi)]
}

/// The standards a library starts with: the signs of NEN 47 on a colour (the suite's own set),
/// which is chosen and named for what it draws, and the same signs in black on the paper.
pub fn starter() -> Vec<HatchStandard> {
    vec![
        HatchStandard { chosen: true, ..HatchStandard::new("openaec", Names::new("NEN 47 in kleur", "NEN 47 in colour", "NEN 47 in Farbe", "NEN 47 en couleur"), Some(HatchSet::OpenAec)) },
        HatchStandard::new("nen47", Names::same("NEN 47"), Some(HatchSet::Nen47)),
    ]
}

/// The path of the node of standard `key`.
pub fn path(key: &str) -> String {
    uuid(&format!("openaec-library/hatchstandard/{key}"))
}

/// A standard as a node of IFCX.
pub fn node(standard: &HatchStandard) -> Value {
    json!({
        "path": path(&standard.key),
        "attributes": {
            "bsi::ifc::prop::Name": standard.name(Lang::En),
            HATCH_STANDARD: standard,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;

    #[test]
    fn a_material_gets_the_hatch_of_its_sign_in_each_standard() {
        let library = Library::starter();
        let [openaec, nen47] = &library.hatch_standards[..] else { panic!("two standards") };
        assert_eq!((openaec.key.as_str(), openaec.chosen, nen47.key.as_str(), nen47.chosen), ("openaec", true, "nen47", false));
        assert_eq!((openaec.name(Lang::Nl), nen47.name(Lang::Nl)), ("NEN 47 in kleur", "NEN 47"), "both draw the signs of NEN 47");
        let timber = library.material("timber").unwrap();
        assert_eq!(openaec.of(timber).cut.as_deref(), Some("openaec-12"));
        assert_eq!(nen47.of(timber).cut.as_deref(), Some("nen47-12"), "softwood, in black on the paper");
        let steel = library.material("steel").unwrap();
        assert_eq!(nen47.of(steel).cut_hatch().map(|h| (h.sign, h.marks.is_empty())), Some((18, true)), "a solid sign is in both sets");
        // every starter material with a sign has a hatch in both standards
        for m in library.materials.iter().filter(|m| m.sign.is_some()) {
            for s in &library.hatch_standards {
                assert!(s.of(m).cut_hatch().is_some_and(|h| Some(h.set) == s.set), "{} under {}", m.key, s.key);
            }
        }
        // a standard without a set gives nothing of itself
        let house = HatchStandard::new("house", Names::same("House"), None);
        assert_eq!(house.of(timber), MaterialHatch::default());
    }

    #[test]
    fn a_material_names_its_own_hatch_under_a_standard() {
        let mut library = Library::starter();
        let own = MaterialHatch { cut: Some("nen47-13".into()), face: Some("nen47-14".into()), from: 100.0, below: Below::Nothing, ..MaterialHatch::default() };
        library.set_material_hatch("timber", "nen47", Some(own.clone())).unwrap();
        assert_eq!(library.material_hatch("timber"), Some(MaterialHatch { cut: Some("openaec-12".into()), ..MaterialHatch::default() }), "the chosen standard is another");
        assert!(library.choose_hatch_standard("nen47"));
        assert_eq!(library.hatch_standard().map(|s| s.key.as_str()), Some("nen47"));
        assert_eq!(library.material_hatch("timber"), Some(own.clone()));
        assert!(own.drawn_at(50.0) && own.drawn_at(100.0) && !own.drawn_at(200.0));
        assert!(MaterialHatch::default().drawn_at(1000.0));
        // what does not hold together is refused, and nothing changes
        let bad = MaterialHatch { cut: Some("nen47-999".into()), ..MaterialHatch::default() };
        assert!(matches!(library.set_material_hatch("timber", "nen47", Some(bad)), Err(LibraryError::BadHatch(_))));
        assert!(matches!(library.set_material_hatch("timber", "din", Some(own.clone())), Err(LibraryError::BadHatch(_))));
        assert!(matches!(library.set_material_hatch("nothing", "nen47", Some(own.clone())), Err(LibraryError::UnknownMaterial(_))));
        assert_eq!(library.material_hatch("timber"), Some(own));
        // taken away, the sign gives it again
        library.set_material_hatch("timber", "nen47", None).unwrap();
        assert_eq!(library.material_hatch("timber").and_then(|h| h.cut).as_deref(), Some("nen47-12"));
        assert!(!library.choose_hatch_standard("din"));
    }

    #[test]
    fn an_offered_standard_is_held_once_chosen_and_hatches_by_the_kind_of_material() {
        let mut library = Library::starter();
        let timber = library.material("timber").unwrap().clone();
        assert_eq!(library.hatch_standard().unwrap().pattern(&timber), None, "the signs of a set are no patterns by kind");
        assert!(library.choose_hatch_standard("iso128"));
        assert_eq!(library.hatch_standards.iter().map(|s| (s.key.as_str(), s.chosen)).collect::<Vec<_>>(), [("openaec", false), ("nen47", false), ("iso128", true)]);
        let iso = library.hatch_standard().unwrap();
        assert_eq!((iso.of(&timber).cut_hatch(), iso.pattern(&timber)), (None, Some(timber.hatch.pattern(DrawingStandard::Iso128))));
        // chosen again it is not held twice, and a copy of it hatches alike
        assert!(library.choose_hatch_standard("openaec") && library.choose_hatch_standard("iso128"));
        assert_eq!(library.hatch_standards.len(), 3);
        let key = library.copy_hatch_standard("iso128", Names::same("House")).unwrap();
        assert_eq!(library.hatch_standards.iter().find(|s| s.key == key).and_then(|s| s.pattern(&timber)), Some(timber.hatch.pattern(DrawingStandard::Iso128)));
        // each has a key of its own, that no standard of the start has
        for s in offered() {
            assert!(s.check().is_ok() && s.set.is_none() && !s.chosen && starter().iter().all(|of| of.key != s.key), "{}", s.key);
        }
    }

    #[test]
    fn a_material_has_lines_of_its_own_under_a_standard() {
        let mut library = Library::starter();
        let lines = HatchPattern { fill: [250, 240, 220], line: [90, 60, 30], angle: 30.0, spacing: 0.08, pair: 0.02, crossed: false, zigzag: false };
        let own = MaterialHatch { cut: Some("openaec-12".into()), lines: Some(lines), face_lines: Some(lines), ..MaterialHatch::default() };
        library.set_material_hatch("timber", "openaec", Some(own.clone())).unwrap();
        let hatch = library.material_hatch("timber").unwrap();
        assert_eq!((hatch.cut_hatch(), hatch.face_hatch()), (None, None), "its own lines come before the catalogue's");
        assert_eq!(library.hatch_standard().unwrap().pattern(library.material("timber").unwrap()), Some(lines));
        // kept in a file
        let read = crate::ifcx::read(&crate::ifcx::file(&library, "test", "test", "2026-11-20T00:00:00Z")).unwrap();
        assert_eq!(read.material_hatch("timber"), Some(own));
        // lines on top of each other, a pair as wide as its spacing and an angle that is none are refused
        for bad in [HatchPattern { spacing: 0.0001, ..lines }, HatchPattern { pair: 0.08, ..lines }, HatchPattern { angle: f64::NAN, ..lines }, HatchPattern { spacing: -1.0, ..lines }] {
            assert!(library.set_material_hatch("timber", "openaec", Some(MaterialHatch { lines: Some(bad), ..MaterialHatch::default() })).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_standard_is_added_as_a_copy_and_kept_in_a_file() {
        let mut library = Library::starter();
        library.set_material_hatch("timber", "nen47", Some(MaterialHatch { cut: Some("nen47-13".into()), from: 50.0, ..MaterialHatch::default() })).unwrap();
        let key = library.copy_hatch_standard("nen47", Names::same("House")).unwrap();
        assert_eq!(key, "house");
        let house = library.hatch_standards.last().unwrap();
        assert_eq!((house.set, house.chosen), (Some(HatchSet::Nen47), false));
        assert_eq!(house.of(library.material("timber").unwrap()).cut.as_deref(), Some("nen47-13"), "what the materials name comes along");
        assert_eq!(library.copy_hatch_standard("nen47", Names::same("House")).unwrap(), "house-2");
        assert!(matches!(library.add_hatch_standard(HatchStandard::new("house", Names::same("House"), None)), Err(LibraryError::Duplicate(_))));
        assert!(library.choose_hatch_standard("house"));
        // through a file and back
        let file = crate::ifcx::file(&library, "test", "test", "2026-11-20T00:00:00Z");
        let read = crate::ifcx::read(&file).unwrap();
        assert_eq!(read.hatch_standards, library.hatch_standards);
        assert_eq!(read.hatch_standard().map(|s| s.key.as_str()), Some("house"));
        assert_eq!(read.material("timber").unwrap().hatches, library.material("timber").unwrap().hatches);
        // a file of before the coloured standard was named after NEN 47 has the name of now
        let mut old = file.clone();
        let text = serde_json::to_string(&old).unwrap().replace("NEN 47 in kleur", "OpenAEC");
        old = serde_json::from_str(&text).unwrap();
        assert_eq!(crate::ifcx::read(&old).unwrap().hatch_standards[0].name(Lang::Nl), "NEN 47 in kleur");
        // a library without standards draws a material by its own sign
        let bare = Library { materials: library.materials.clone(), ..Library::default() };
        assert_eq!(bare.material_hatch("timber").and_then(|h| h.cut).as_deref(), Some("openaec-12"));
        // merged into a library that has a chosen one, a standard comes unchosen
        let mut other = Library::starter();
        other.merge(&library);
        assert_eq!(other.hatch_standards.iter().filter(|s| s.chosen).map(|s| s.key.as_str()).collect::<Vec<_>>(), ["openaec"]);
        assert_eq!(other.hatch_standards.len(), 4);
    }
}
