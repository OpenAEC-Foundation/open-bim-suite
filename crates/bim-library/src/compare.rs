//! Two items of a library side by side, and the types made of a material.
//!
//! Two materials, two build-ups, two linear types or two system types are compared by what is
//! known of them ([`Library::compare`]): a row for each thing one of the two says, with what the
//! other says of it. Nothing is worked out for it that an item does not say itself.

use crate::detail::{Datum, Detail};
use crate::{ifcx, millimetres, Lang, Library};

/// What kind of item is compared, or is made of a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Material,
    BuildUp,
    Linear,
    System,
}

/// One thing known of two items: what it is called, and what each of them says; none where it
/// says nothing of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub values: [Option<String>; 2],
}

impl Row {
    /// Whether the two say the same.
    pub fn same(&self) -> bool {
        self.values[0] == self.values[1]
    }
}

impl Library {
    /// The rows of items `a` and `b` of `kind` side by side, in the order `a` says them, then
    /// what `b` alone says; none where the library lacks one of them. Their keys are left out:
    /// those of two items always differ.
    pub fn compare(&self, kind: Kind, a: &str, b: &str, lang: Lang) -> Vec<Row> {
        let (Some(a), Some(mut b)) = (self.said(kind, a, lang), self.said(kind, b, lang)) else { return Vec::new() };
        // of rows with one label (the layers of a system) the first goes with the first
        let mut rows: Vec<Row> = a
            .into_iter()
            .map(|(label, value)| {
                let other = b.iter().position(|(l, _)| *l == label).map(|at| b.remove(at).1);
                Row { label, values: [Some(value), other] }
            })
            .collect();
        rows.extend(b.into_iter().map(|(label, value)| Row { label, values: [None, Some(value)] }));
        rows
    }

    /// The items `a` can be compared with: those of its kind and, of types, of its role or
    /// group; each with its name in `lang`.
    pub fn comparable(&self, kind: Kind, a: &str, lang: Lang) -> Vec<(String, String)> {
        let owned = |all: Vec<(&str, String)>| all.into_iter().filter(|(id, _)| *id != a).map(|(id, name)| (id.to_string(), name)).collect();
        match kind {
            Kind::Material => owned(self.materials.iter().map(|m| (m.key.as_str(), m.name(lang).to_string())).collect()),
            Kind::BuildUp => self.buildup(a).map_or_else(Vec::new, |t| owned(self.names(t.role, lang))),
            Kind::Linear => self.linear_type(a).map_or_else(Vec::new, |t| owned(self.linear_names(t.role, lang))),
            Kind::System => self.system_type(a).map_or_else(Vec::new, |t| owned(self.system_names(t.group, lang))),
        }
    }

    /// The build-ups, linear types and system types with a part of material `key`: the kind, the
    /// id and the name in `lang` of each, in library order.
    pub fn types_of_material(&self, key: &str, lang: Lang) -> Vec<(Kind, String, String)> {
        let mut out = Vec::new();
        for t in self.buildups.iter().filter(|t| t.layers.iter().any(|l| l.material == key)) {
            out.push((Kind::BuildUp, t.id.clone(), self.name(&t.id, lang).unwrap_or_default()));
        }
        for t in self.linear_types.iter().filter(|t| t.material == key) {
            out.push((Kind::Linear, t.id.clone(), self.linear_name(&t.id, lang).unwrap_or_default()));
        }
        let of_layer = |l: &crate::system::SystemLayer| l.panels.material == key || l.members.as_ref().is_some_and(|m| m.material == key);
        for t in self.system_types.iter().filter(|t| t.members.material == key || t.panels.material == key || t.layers.iter().any(of_layer)) {
            out.push((Kind::System, t.id.clone(), self.system_name(&t.id, lang).unwrap_or_default()));
        }
        out
    }

    /// What is known of item `id` of `kind`, each with what it is called; none where the library
    /// has no such item.
    fn said(&self, kind: Kind, id: &str, lang: Lang) -> Option<Vec<(String, String)>> {
        let of = |data: Vec<Datum>| -> Vec<(String, String)> {
            // (the key says which item it is, not what it is)
            data.into_iter().filter(|d| !(d.en == "Key" && d.from == Detail::D500)).map(|d| (say(lang, d.nl, d.en).to_string(), d.value)).collect()
        };
        let (mut rows, delivery, path) = match kind {
            Kind::Material => (of(self.material(id)?.data(lang)), Vec::new(), ifcx::material_path(id)),
            Kind::Linear => {
                let t = self.linear_type(id)?;
                (of(t.data(&self.materials, lang)), t.delivery_properties(), ifcx::linear_type_path(id))
            }
            Kind::System => {
                let t = self.system_type(id)?;
                (of(t.data(&self.materials, lang)), t.delivery_properties(), ifcx::system_type_path(id))
            }
            Kind::BuildUp => {
                let t = self.buildup(id)?;
                let mut rows = vec![
                    (say(lang, "Naam", "Name").to_string(), self.name(id, lang)?),
                    (say(lang, "Dikte", "Thickness").to_string(), format!("{} mm", millimetres(t.thickness(), lang))),
                    ("NL-SfB".to_string(), t.nlsfb(&self.materials)),
                ];
                for (at, layer) in t.layers.iter().enumerate() {
                    let made = self.material(&layer.material).map_or(layer.material.as_str(), |m| m.name(lang));
                    rows.push((format!("{} {}", say(lang, "Laag", "Layer"), at + 1), format!("{made} {} mm", millimetres(layer.thickness, lang))));
                }
                (rows, t.delivery_properties(&self.materials), ifcx::buildup_path(id))
            }
        };
        for (name, value) in delivery {
            let label = match name {
                "IsExternal" => say(lang, "Buiten", "External"),
                "LoadBearing" => say(lang, "Dragend", "Load-bearing"),
                "FireRating" => say(lang, "Brandwerendheid", "Fire rating"),
                other => other,
            };
            let value = match value {
                serde_json::Value::Bool(true) => say(lang, "ja", "yes").to_string(),
                serde_json::Value::Bool(false) => say(lang, "nee", "no").to_string(),
                serde_json::Value::String(text) => text,
                other => other.to_string(),
            };
            rows.push((label.to_string(), value));
        }
        if let Some((cost, _)) = self.cost(&path) {
            rows.push((say(lang, "Prijs", "Price").to_string(), cost.label()));
        }
        Some(rows)
    }
}

fn say<'a>(lang: Lang, nl: &'a str, en: &'a str) -> &'a str {
    if lang == Lang::Nl { nl } else { en }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_build_ups_stand_side_by_side_row_by_row() {
        let mut library = Library::starter();
        let own = library.buildups[0].clone();
        let mut other = own.clone();
        other.id = "test.other".into();
        other.name = Some("Another wall".into());
        other.layers[0].thickness += 0.02;
        other.layers.push(crate::buildup::Layer::new("concrete", 0.1));
        other.delivery.fire_rating = Some("as agreed".into());
        library.add_buildup(other).unwrap();
        let rows = library.compare(Kind::BuildUp, &own.id, "test.other", Lang::En);
        let of = |label: &str| rows.iter().find(|r| r.label == label).unwrap_or_else(|| panic!("{label}: {rows:?}"));
        assert!(!of("Name").same() && !of("Thickness").same() && !of("Layer 1").same());
        assert_eq!(of("Name").values[1].as_deref(), Some("Another wall"));
        // what only one of the two has or says stands beside nothing
        let last = format!("Layer {}", own.layers.len() + 1);
        assert!(of(&last).values[0].is_none() && of(&last).values[1].as_deref().is_some_and(|v| v.ends_with(" 100 mm")));
        assert_eq!(of("Fire rating").values, [None, Some("as agreed".to_string())]);
        // an item is just as itself, in both languages, and one that is not there has no rows
        for lang in Lang::ALL {
            let same = library.compare(Kind::BuildUp, &own.id, &own.id, lang);
            assert!(!same.is_empty() && same.iter().all(Row::same));
        }
        assert!(library.compare(Kind::BuildUp, &own.id, "none", Lang::En).is_empty());
        // it is offered beside those of its role, never beside itself
        let offered = library.comparable(Kind::BuildUp, &own.id, Lang::En);
        assert!(offered.iter().any(|(id, _)| id == "test.other") && offered.iter().all(|(id, _)| *id != own.id && library.buildup(id).is_some_and(|b| b.role == own.role)));
    }

    #[test]
    fn a_material_says_which_types_are_made_of_it() {
        let library = Library::starter();
        let used = library.types_of_material("concrete", Lang::En);
        assert!(!used.is_empty());
        for (kind, id, name) in &used {
            assert!(!name.is_empty());
            if *kind == Kind::BuildUp {
                assert!(library.buildup(id).unwrap().layers.iter().any(|l| l.material == "concrete"));
            }
        }
        let layered = library.buildups.iter().filter(|b| b.layers.iter().any(|l| l.material == "concrete")).count();
        assert_eq!(used.iter().filter(|(kind, _, _)| *kind == Kind::BuildUp).count(), layered);
        assert!(library.types_of_material("no such material", Lang::En).is_empty());
    }
}
