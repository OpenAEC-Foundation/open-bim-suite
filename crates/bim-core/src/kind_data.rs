//! What a linear element has of its kind beyond the line and the profile.
//!
//! A pile has a number, a mark, a type, a cone resistance profile and a driving zone; a
//! reinforcing bar may be a hairpin with a leg. Every other kind has nothing of the sort. They are
//! one value of the element, keyed by its kind ([`LinearData`]), so code asks the element for the
//! data of its kind ([`crate::Element::pile`], [`crate::Element::bar`]) and does not read loose
//! optional fields.
//!
//! # In files
//!
//! A file of any version holds them as fields of the element beside its definition:
//! `pile_number`, `pile_mark`, `pile`, `reinforcing_bar` and `hairpin_leg`. The writer keeps that
//! form, so nothing changes on disk, and the reader takes that form: a pile is an element with a
//! `pile_number` or a `pile`, a bar one with `reinforcing_bar` or a `hairpin_leg`, a pile before a
//! bar as the kind always followed them. A `pile_mark` with neither a number nor a type, and
//! the bar fields of a pile, were never read as anything and are dropped.

use crate::pile::PileData;
use crate::LinearKind;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A pile's own data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PileInfo {
    /// The issued pile number; zero asks for the next one on refresh.
    pub number: Option<u64>,
    /// The mark kept through changes of shape or position.
    pub mark: Option<String>,
    /// What it has besides its number: its type, its cone resistance profile and its zone. None
    /// where the file has none.
    pub data: Option<PileData>,
}

/// A reinforcing bar's own data.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BarInfo {
    /// The leg of a hairpin: the bar's definition then locates the two tips of its U.
    pub hairpin_leg: Option<f64>,
    /// What it is for, when it is said (additional bars, a starter net).
    pub sort: Option<crate::reinforcement::BarSort>,
}

/// The data of a linear element's kind: none for most kinds.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum LinearData {
    #[default]
    None,
    Pile(PileInfo),
    Bar(BarInfo),
    /// A skirting board: it says no more of itself than that it is one.
    Skirting,
}

impl LinearData {
    /// The kind this data makes the element, where it makes one.
    pub fn kind(&self) -> Option<LinearKind> {
        match self {
            LinearData::None => None,
            LinearData::Pile(_) => Some(LinearKind::Pile),
            LinearData::Bar(_) => Some(LinearKind::ReinforcingBar),
            LinearData::Skirting => Some(LinearKind::Skirting),
        }
    }

    /// The data of a bar, a hairpin where it has a leg.
    pub fn bar_of(hairpin_leg: Option<f64>) -> Self {
        LinearData::Bar(BarInfo { hairpin_leg, sort: None })
    }

    /// A pile's data.
    pub fn pile(&self) -> Option<&PileInfo> {
        match self {
            LinearData::Pile(pile) => Some(pile),
            _ => None,
        }
    }

    /// A bar's data.
    pub fn bar(&self) -> Option<&BarInfo> {
        match self {
            LinearData::Bar(bar) => Some(bar),
            _ => None,
        }
    }

    /// A bar's data, to change where it is one.
    pub fn bar_mut(&mut self) -> Option<&mut BarInfo> {
        match self {
            LinearData::Bar(bar) => Some(bar),
            _ => None,
        }
    }

    /// A pile's data, to change: what is not a pile becomes one with nothing yet.
    pub fn pile_mut(&mut self) -> &mut PileInfo {
        if !matches!(self, LinearData::Pile(_)) {
            *self = LinearData::Pile(PileInfo::default());
        }
        match self {
            LinearData::Pile(pile) => pile,
            _ => unreachable!("made a pile above"),
        }
    }

    /// A pile's type, cone resistance and zone, to change: a pile without them gets them empty.
    pub fn pile_data_mut(&mut self) -> &mut PileData {
        self.pile_mut().data.get_or_insert_with(PileData::default)
    }

    /// A pile's type, cone resistance and zone, to change where it has them; none for what is no
    /// pile or has none.
    pub fn existing_pile_data_mut(&mut self) -> Option<&mut PileData> {
        match self {
            LinearData::Pile(pile) => pile.data.as_mut(),
            _ => None,
        }
    }

    /// A copy is a new pile: zero requests the next issued number on refresh, and the mark is
    /// not kept.
    pub fn issued_afresh(&mut self) {
        if let LinearData::Pile(pile) = self {
            pile.number = pile.number.map(|_| 0);
            pile.mark = None;
        }
    }
}

/// The fields a file holds, beside the element's definition.
#[derive(Serialize, Deserialize)]
struct Loose<'a> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pile_number: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pile_mark: Option<std::borrow::Cow<'a, str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pile: Option<std::borrow::Cow<'a, PileData>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    reinforcing_bar: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hairpin_leg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bar_sort: Option<crate::reinforcement::BarSort>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    skirting: bool,
}

impl Serialize for LinearData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use std::borrow::Cow;
        let none = Loose { pile_number: None, pile_mark: None, pile: None, reinforcing_bar: false, hairpin_leg: None, bar_sort: None, skirting: false };
        match self {
            LinearData::None => none.serialize(serializer),
            LinearData::Skirting => Loose { skirting: true, ..none }.serialize(serializer),
            LinearData::Pile(p) => {
                // a pile with no number and no type is still a pile: it says so with an empty type
                let empty = PileData::default();
                let data = p.data.as_ref().or_else(|| p.number.is_none().then_some(&empty));
                Loose { pile_number: p.number, pile_mark: p.mark.as_deref().map(Cow::Borrowed), pile: data.map(Cow::Borrowed), ..none }.serialize(serializer)
            }
            LinearData::Bar(b) => Loose { reinforcing_bar: true, hairpin_leg: b.hairpin_leg, bar_sort: b.sort, ..none }.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for LinearData {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let loose = Loose::deserialize(deserializer)?;
        Ok(if loose.pile_number.is_some() || loose.pile.is_some() {
            LinearData::Pile(PileInfo { number: loose.pile_number, mark: loose.pile_mark.map(|m| m.into_owned()), data: loose.pile.map(|p| p.into_owned()) })
        } else if loose.reinforcing_bar || loose.hairpin_leg.is_some() {
            LinearData::Bar(BarInfo { hairpin_leg: loose.hairpin_leg, sort: loose.bar_sort })
        } else if loose.skirting {
            LinearData::Skirting
        } else {
            LinearData::None
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(value: serde_json::Value) -> LinearData {
        #[derive(Deserialize)]
        struct Holder {
            #[serde(flatten)]
            data: LinearData,
        }
        serde_json::from_value::<Holder>(value).unwrap().data
    }

    #[test]
    fn the_fields_of_a_file_make_the_data_of_one_kind() {
        assert_eq!(read(json!({})), LinearData::None);
        assert_eq!(read(json!({"pile_number": 3})).kind(), Some(LinearKind::Pile));
        assert_eq!(read(json!({"pile": {}})).kind(), Some(LinearKind::Pile));
        assert_eq!(read(json!({"skirting": true})).kind(), Some(LinearKind::Skirting));
        assert_eq!(serde_json::to_value(LinearData::Skirting).unwrap(), json!({"skirting": true}));
        assert_eq!(read(json!({"reinforcing_bar": true})).kind(), Some(LinearKind::ReinforcingBar));
        assert_eq!(read(json!({"hairpin_leg": 0.4})), LinearData::Bar(BarInfo { hairpin_leg: Some(0.4), sort: None }));
        // a pile before a bar, and a mark alone is nothing
        assert_eq!(read(json!({"pile_number": 2, "reinforcing_bar": true})).kind(), Some(LinearKind::Pile));
        assert_eq!(read(json!({"pile_mark": "P1"})), LinearData::None);
    }

    #[test]
    fn a_pile_with_nothing_is_written_with_an_empty_type_so_it_stays_a_pile() {
        let written = serde_json::to_value(LinearData::Pile(PileInfo::default())).unwrap();
        assert_eq!(written, json!({"pile": {}}));
        assert_eq!(read(written).kind(), Some(LinearKind::Pile));
        // a numbered pile with no type writes none
        assert_eq!(serde_json::to_value(LinearData::Pile(PileInfo { number: Some(0), ..Default::default() })).unwrap(), json!({"pile_number": 0}));
    }

    #[test]
    fn a_copy_is_issued_afresh() {
        let mut data = LinearData::Pile(PileInfo { number: Some(3), mark: Some("P3".into()), data: None });
        data.issued_afresh();
        assert_eq!(data, LinearData::Pile(PileInfo { number: Some(0), mark: None, data: None }));
        let mut unnumbered = LinearData::Pile(PileInfo::default());
        unnumbered.issued_afresh();
        assert_eq!(unnumbered, LinearData::Pile(PileInfo::default()));
    }
}
