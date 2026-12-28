//! What is known of a connection, a service and a cover type, as rows: what each is called and
//! what the type says of it.

use super::say;
use crate::connection::ConnectionType;
use crate::service::{CoverType, ServiceType};
use crate::steps::{Repeat, Size, Step};
use crate::{millimetres, Lang, Library};

type Rows = Vec<(String, String)>;

impl Library {
    fn made_name(&self, key: &str, lang: Lang) -> String {
        self.material(key).map_or(key, |m| m.name(lang)).to_string()
    }

    /// Its name, what it joins and how, each of its sizes, its steps, its material, its code and
    /// its stiffness; of a fitting of a service its loss factor and its article number too.
    pub(super) fn rows_of_connection(&self, t: &ConnectionType, lang: Lang) -> Rows {
        let mut rows = vec![
            (say(lang, "Naam", "Name").to_string(), t.name(lang)),
            (say(lang, "Tussen", "Between").to_string(), t.between.name(lang).to_string()),
            (say(lang, "Verbinding", "Connection").to_string(), t.recipe.name(lang)),
        ];
        rows.extend(t.recipe.sizes(lang).into_iter().map(|(label, value)| (label.to_string(), value)));
        rows.extend(t.steps.iter().enumerate().map(|(at, step)| (format!("{} {}", say(lang, "Stap", "Step"), at + 1), self.step_said(step, lang))));
        rows.extend(t.material.as_deref().map(|key| (say(lang, "Materiaal", "Material").to_string(), self.made_name(key, lang))));
        rows.extend(t.nlsfb().map(|code| ("NL-SfB".to_string(), code)));
        rows.extend(t.stiffness.map(|k| (say(lang, "Rotatiestijfheid", "Rotational stiffness").to_string(), format!("{k} kNm/rad"))));
        rows.extend(t.loss_factor.map(|factor| (say(lang, "Weerstandsgetal ζ", "Loss factor ζ").to_string(), factor.to_string())));
        rows.extend(t.article.clone().map(|article| (say(lang, "Artikelnummer", "Article number").to_string(), article)));
        rows
    }

    /// All a step of a connection says: two that say the same are the same.
    fn step_said(&self, step: &Step, lang: Lang) -> String {
        let three = |of: &[Size; 3]| of.iter().map(|s| s.text(lang)).collect::<Vec<_>>().join(" × ");
        let at = |of: &[Size; 3]| format!("{} ({})", say(lang, "op", "at"), of.iter().map(|s| s.text(lang)).collect::<Vec<_>>().join("; "));
        let along = |way: &crate::steps::Along| {
            use crate::steps::Along;
            match way {
                Along::Out => say(lang, "naar buiten", "out"),
                Along::Across => say(lang, "dwars", "across"),
                Along::Up => say(lang, "omhoog", "up"),
            }
            .to_string()
        };
        let act = |act: &crate::steps::Act| say(lang, act.names().0, act.names().1).to_string();
        let again = |r: &Repeat| (r.count > 1).then(|| format!("{} × ({})", r.count, r.by.iter().map(|s| s.text(lang)).collect::<Vec<_>>().join("; ")));
        let made = |key: &Option<String>| key.as_deref().map(|key| self.made_name(key, lang));
        let mut said = vec![say(lang, step.names().0, step.names().1).to_string()];
        match step {
            Step::Stop { gap } => said.push(gap.text(lang)),
            Step::Weld { throat } => said.push(format!("a = {}", millimetres(*throat, lang))),
            Step::For { member } => said.push(member.to_string()),
            Step::Block { at: place, size, act: does, material, repeat } => {
                said.extend([three(size), act(does), at(place)]);
                said.extend(made(material).into_iter().chain(again(repeat)));
            }
            Step::Rod { at: place, along: way, diameter, length, act: does, material, repeat } => {
                said.extend([format!("Ø {} × {}", millimetres(*diameter, lang), length.text(lang)), along(way), act(does), at(place)]);
                said.extend(made(material).into_iter().chain(again(repeat)));
            }
            Step::Bolt { at: place, along: way, diameter, hole, grip, repeat } => {
                said.extend([format!("M{} × {}", millimetres(*diameter, lang), grip.text(lang)), format!("{} {}", say(lang, "gat", "hole"), millimetres(*hole, lang)), along(way), at(place)]);
                said.extend(again(repeat));
            }
        }
        said.join(" · ")
    }

    /// Its name, its section, its material, the standard of its sizes, its code, the fittings it
    /// takes and each size of its series under its nominal size.
    pub(super) fn rows_of_service(&self, t: &ServiceType, lang: Lang) -> Rows {
        let fittings = &t.fittings;
        let mut rows = vec![
            (say(lang, "Naam", "Name").to_string(), t.name(lang).to_string()),
            (say(lang, "Doorsnede", "Section").to_string(), t.section.name(lang).to_string()),
            (say(lang, "Materiaal", "Material").to_string(), self.made_name(&t.material, lang)),
        ];
        rows.extend(t.standard.iter().map(|standard| (say(lang, "Norm", "Standard").to_string(), standard.clone())));
        rows.extend(t.length.map(|long| (say(lang, "Handelslengte", "Stock length").to_string(), format!("{} mm", millimetres(long, lang)))));
        rows.push(("NL-SfB".to_string(), t.nlsfb()));
        rows.push((say(lang, "Bocht", "Bend").to_string(), fittings.bend.name(lang).to_string()));
        rows.push((say(lang, "Bochtstraal (× de maat)", "Bend radius (× the size)").to_string(), fittings.radius.to_string()));
        rows.push((say(lang, "Aftakking", "Branch").to_string(), fittings.tee.name(lang).to_string()));
        rows.push((say(lang, "Verloop", "Transition").to_string(), fittings.transition.name(lang).to_string()));
        rows.push((say(lang, "Verbinding", "Joint").to_string(), fittings.joint.name(lang).to_string()));
        rows.extend(t.sizes.iter().map(|size| (size.nominal.clone(), format!("{} mm, {} {} mm", size.outside(t.section, lang), say(lang, "wand", "wall"), millimetres(size.wall, lang)))));
        rows
    }

    pub(super) fn rows_of_cover(&self, t: &CoverType, lang: Lang) -> Rows {
        vec![
            (say(lang, "Naam", "Name").to_string(), t.name(&self.materials, lang)),
            (say(lang, "Materiaal", "Material").to_string(), self.made_name(&t.material, lang)),
            (say(lang, "Dikte", "Thickness").to_string(), format!("{} mm", millimetres(t.thickness, lang))),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::compare::{Kind, Row};
    use crate::connection::Recipe;
    use crate::link::LinkKind;
    use crate::{Lang, Library};

    fn row<'a>(rows: &'a [Row], label: &str) -> &'a Row {
        rows.iter().find(|r| r.label == label).unwrap_or_else(|| panic!("{label}: {rows:?}"))
    }

    fn differ(rows: &[Row]) -> Vec<&str> {
        rows.iter().filter(|r| !r.same()).map(|r| r.label.as_str()).collect()
    }

    #[test]
    fn types_of_every_kind_stand_beside_those_of_their_own_group_alone() {
        let library = Library::starter();
        for kind in LinkKind::ALL {
            let ids = library.ids(kind);
            let of = Kind::from(kind);
            for lang in Lang::ALL {
                let same = library.compare(of, &ids[0], &ids[0], lang);
                assert!(!same.is_empty() && same.iter().all(Row::same), "{kind:?}");
                assert!(same.iter().all(|r| !r.label.is_empty()), "{same:?}");
            }
            for (id, name) in ids.iter().take(3).flat_map(|id| library.comparable(of, id, Lang::En).into_iter().inspect(move |(other, _)| assert_ne!(other, id))) {
                assert!(ids.contains(&id) && !name.is_empty(), "{kind:?}: {id}");
            }
            assert!(library.compare(of, &ids[0], "none", Lang::En).is_empty() && library.comparable(of, "none", Lang::En).is_empty());
        }
        let group = |id: &str| library.object_type(id).unwrap().group;
        let family = |id: &str| library.connection_type(id).unwrap().family;
        let carrier = |id: &str| library.service_type(id).unwrap().carrier;
        let place = |id: &str| library.cover_type(id).unwrap().place;
        for id in library.ids(LinkKind::Object) {
            assert!(library.comparable(Kind::Object, &id, Lang::En).iter().all(|(other, _)| group(other) == group(&id)));
        }
        let (c, s, v) = (&library.connection_types[0].id, &library.service_types[0].id, &library.cover_types[0].id);
        let (cs, ss, vs) = (library.comparable(Kind::Connection, c, Lang::En), library.comparable(Kind::Service, s, Lang::En), library.comparable(Kind::Cover, v, Lang::En));
        assert!(!cs.is_empty() && cs.iter().all(|(id, _)| family(id) == family(c)));
        assert!(!ss.is_empty() && ss.iter().all(|(id, _)| carrier(id) == carrier(s)));
        assert!(!vs.is_empty() && vs.iter().all(|(id, _)| place(id) == place(v)));
    }

    #[test]
    fn two_objects_differ_in_a_property_under_its_own_name() {
        let mut library = Library::starter();
        let mut a = library.object_types[0].clone();
        (a.id, a.properties) = ("test.a".into(), vec![("Power".into(), "40 W".into()), ("Colour".into(), "white".into())]);
        let mut b = a.clone();
        (b.id, b.properties) = ("test.b".into(), vec![("Colour".into(), "white".into()), ("Power".into(), "60 W".into())]);
        b.size[2] += 0.1;
        library.object_types.extend([a, b]);
        library.set_mark(&LinkKind::Object.path("test.b"), "O-2").unwrap();
        let rows = library.compare(Kind::Object, "test.a", "test.b", Lang::En);
        assert_eq!(differ(&rows), ["Size", "Power", "Mark"], "the order of the properties is no difference");
        assert_eq!(row(&rows, "Power").values, [Some("40 W".to_string()), Some("60 W".to_string())]);
        assert_eq!(row(&rows, "Mark").values, [None, Some("O-2".to_string())]);
    }

    #[test]
    fn two_connections_differ_in_a_size_and_in_a_step() {
        let mut library = Library::starter();
        let mut plate = library.connection_types.iter().find(|c| matches!(c.recipe, Recipe::FinPlate { .. })).expect("a fin plate").clone();
        let first = plate.id.clone();
        plate.id = "test.plate".into();
        plate.names = Some(crate::Names::same("own plate"));
        plate.stiffness = Some(1500.0);
        if let Recipe::FinPlate { edge, .. } = &mut plate.recipe {
            *edge += 0.01;
        }
        library.connection_types.push(plate);
        let rows = library.compare(Kind::Connection, &first, "test.plate", Lang::En);
        assert_eq!(differ(&rows), ["Name", "Edge distance", "Rotational stiffness"]);
        // of one made of steps, what a step does and where
        let mut housed = library.connection_type("timber.housed").expect("one of steps").clone();
        housed.id = "test.housed".into();
        housed.steps.swap(0, 1);
        library.connection_types.push(housed);
        let rows = library.compare(Kind::Connection, "timber.housed", "test.housed", Lang::En);
        assert_eq!(differ(&rows), ["Step 1", "Step 2"]);
    }

    #[test]
    fn two_fittings_differ_in_their_loss_factor_and_their_article_number() {
        let mut library = Library::starter();
        let mut own = library.connection_types.iter().find(|c| c.recipe.loses()).expect("a fitting").clone();
        let first = own.id.clone();
        (own.id, own.loss_factor, own.article) = ("test.fitting".into(), Some(0.35), Some("B-300".into()));
        library.connection_types.push(own);
        let rows = library.compare(Kind::Connection, &first, "test.fitting", Lang::En);
        assert_eq!(differ(&rows), ["Loss factor ζ", "Article number"]);
        assert_eq!(row(&rows, "Loss factor ζ").values, [None, Some("0.35".to_string())]);
    }

    #[test]
    fn two_services_differ_in_a_size_under_its_nominal_size() {
        let mut library = Library::starter();
        let mut own = library.service_types[0].clone();
        let first = own.id.clone();
        own.id = "test.service".into();
        let gone = own.sizes.remove(0).nominal;
        own.sizes[0].wall += 0.001;
        own.fittings.radius += 1.0;
        let thicker = own.sizes[0].nominal.clone();
        library.service_types.push(own);
        let rows = library.compare(Kind::Service, &first, "test.service", Lang::En);
        assert_eq!(differ(&rows), ["Bend radius (× the size)", gone.as_str(), thicker.as_str()]);
        assert!(row(&rows, &gone).values[1].is_none());
    }

    #[test]
    fn two_covers_differ_in_what_they_are_of_and_how_thick() {
        let mut library = Library::starter();
        let mut own = library.cover_types[0].clone();
        let first = own.id.clone();
        (own.id, own.material) = ("test.cover".into(), "brick".into());
        own.thickness += 0.005;
        library.cover_types.push(own);
        assert_eq!(differ(&library.compare(Kind::Cover, &first, "test.cover", Lang::En)), ["Name", "Material", "Thickness"]);
    }
}
