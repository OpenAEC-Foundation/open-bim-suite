//! The maker's data of an item: who makes it, under which article number and GTIN, and where
//! its page is.
//!
//! [`Maker`] is the maker aspect of an item ([`crate::aspect`]): every value is given or left
//! open, and the aspect's source and date say where they are from. A GTIN is checked by its
//! check digit (GS1: 8, 12, 13 or 14 digits), a link must be a web address. No maker, article
//! or number is in the library: an office, or a file of the maker, fills them in.

use crate::aspect::{Aspect, Kind, Origin};
use crate::{Library, LibraryError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The maker's data of an item.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Maker {
    /// The maker's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The maker's article number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub article: Option<String>,
    /// The Global Trade Item Number, digits only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gtin: Option<String>,
    /// A web address of the product.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// Whether `gtin` is a GTIN of 8, 12, 13 or 14 digits whose last digit is its check digit: the
/// digits before it, weighed 3 and 1 from the right, add up with it to a multiple of ten.
pub fn is_gtin(gtin: &str) -> bool {
    if !matches!(gtin.len(), 8 | 12 | 13 | 14) || !gtin.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let digits: Vec<u32> = gtin.bytes().map(|b| u32::from(b - b'0')).collect();
    let (check, body) = digits.split_last().expect("digits");
    let sum: u32 = body.iter().rev().enumerate().map(|(i, d)| d * if i % 2 == 0 { 3 } else { 1 }).sum();
    (10 - sum % 10) % 10 == *check
}

impl Maker {
    /// Whether it says nothing.
    pub fn is_empty(&self) -> bool {
        *self == Maker::default()
    }

    /// Refused when a value is given and blank, a GTIN has no valid check digit, or a link is
    /// no web address (`http://` or `https://`, with a host, and no spaces).
    pub fn check(&self) -> Result<(), LibraryError> {
        let bad = |what: &str| Err(LibraryError::BadAspect(what.into()));
        for text in [&self.name, &self.article].into_iter().flatten() {
            if text.trim().is_empty() {
                return bad("a name or article number that is not blank");
            }
        }
        if self.gtin.as_deref().is_some_and(|gtin| !is_gtin(gtin)) {
            return bad("a GTIN of 8, 12, 13 or 14 digits with its check digit");
        }
        if let Some(link) = &self.link {
            let host = link.strip_prefix("https://").or_else(|| link.strip_prefix("http://")).unwrap_or("");
            if host.is_empty() || host.starts_with('/') || link.chars().any(char::is_whitespace) {
                return bad("a link that is a web address (https://...)");
            }
        }
        Ok(())
    }

    /// The data as the maker aspect of the item at `item`.
    pub fn aspect(&self, item: &str, origin: Origin) -> Result<Aspect, LibraryError> {
        self.check()?;
        let properties = match serde_json::to_value(self) {
            Ok(Value::Object(map)) => map.into_iter().collect(),
            _ => Default::default(),
        };
        Ok(Aspect { item: item.into(), kind: Kind::Maker, origin, properties })
    }

    /// The data a maker aspect holds.
    pub fn of(aspect: &Aspect) -> Result<Maker, LibraryError> {
        if aspect.kind != Kind::Maker {
            return Err(LibraryError::BadAspect("a maker aspect".into()));
        }
        let maker: Maker = serde_json::from_value(Value::Object(aspect.properties.clone().into_iter().collect())).map_err(|e| LibraryError::Unreadable(format!("maker of {}: {e}", aspect.item)))?;
        maker.check()?;
        Ok(maker)
    }
}

impl Library {
    /// The maker's data of the item at `item`, where it has an aspect that reads, with where it
    /// is from.
    pub fn maker(&self, item: &str) -> Option<(Maker, &Origin)> {
        let aspect = self.aspect(item, Kind::Maker)?;
        Maker::of(aspect).ok().map(|maker| (maker, &aspect.origin))
    }

    /// Gives the item at `item` its maker's data; data that say nothing take the aspect away.
    pub fn set_maker(&mut self, item: &str, maker: &Maker, origin: Origin) -> Result<(), LibraryError> {
        if maker.is_empty() {
            self.remove_aspect(item, Kind::Maker);
            return Ok(());
        }
        self.set_aspect(maker.aspect(item, origin)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> Origin {
        Origin { source: "the maker's data sheet".into(), date: "2026-12-03".into(), region: None }
    }

    #[test]
    fn a_gtin_has_its_check_digit() {
        // examples of the GS1 check digit: a GTIN-13, a GTIN-8 and a GTIN-12
        for good in ["4006381333931", "96385074", "036000291452"] {
            assert!(is_gtin(good), "{good}");
        }
        for bad in ["4006381333932", "96385075", "", "400638133393", "40063813339A1", "4006 381333931", "123"] {
            assert!(!is_gtin(bad), "{bad}");
        }
    }

    #[test]
    fn an_item_has_its_makers_data_with_a_source() {
        let mut library = Library::starter();
        let item = crate::ifcx::material_path(&library.materials[0].key);
        let maker = Maker { name: Some("A maker".into()), article: Some("AB-12".into()), gtin: Some("4006381333931".into()), link: Some("https://example.org/ab-12".into()) };
        library.set_maker(&item, &maker, origin()).unwrap();
        assert_eq!(library.maker(&item), Some((maker.clone(), &origin())));
        // what is none is refused and nothing changes
        for bad in [Maker { gtin: Some("4006381333932".into()), ..maker.clone() }, Maker { link: Some("example.org".into()), ..maker.clone() }, Maker { link: Some("https://".into()), ..maker.clone() }, Maker { link: Some("https://a b".into()), ..maker.clone() }, Maker { article: Some("  ".into()), ..maker.clone() }] {
            assert!(matches!(library.set_maker(&item, &bad, origin()), Err(LibraryError::BadAspect(_))), "{bad:?}");
        }
        assert!(matches!(library.set_maker("no-such-node", &maker, origin()), Err(LibraryError::BadAspect(_))));
        assert!(matches!(library.set_maker(&item, &maker, Origin { date: "soon".into(), ..origin() }), Err(LibraryError::BadAspect(_))));
        assert_eq!(library.maker(&item).map(|(m, _)| m), Some(maker.clone()));
        // through a file
        let file = crate::ifcx::file(&library, "test", "test", "2026-12-03T00:00:00Z");
        let read = crate::ifcx::read(&file).unwrap();
        assert_eq!(read.maker(&item), Some((maker, &origin())));
        // data that say nothing take the aspect away
        library.set_maker(&item, &Maker::default(), origin()).unwrap();
        assert_eq!((library.maker(&item), library.aspects.len()), (None, 0));
    }
}
