#![allow(dead_code)]
use suite_library::materials::*;
use crate::app::ext::*;
use suite_library::{Shelf};
use crate::app::{App, Message};
use bim_library::{Below, HatchKind, Lang, Library, Material, Names};
use openaec_ui::Language;

use suite_library::{LibrariesMessage, Source};


#[test]
fn a_material_takes_a_hatch_of_its_own_from_the_catalogue() {
    let mut app = App::default();
    let _ = app.material_update(MaterialMessage::Pick("timber".into()));
    assert_eq!(app.library.material("timber").unwrap().sign.as_deref(), Some("openaec-12"), "timber starts with the softwood sign");
    let _ = app.material_update(MaterialMessage::Sign(Some("openaec-12-oak".into())));
    assert_eq!(app.library.material("timber").unwrap().catalogue_hatch().map(|h| h.name(Lang::En)), Some("oak"));
    // what the catalogue lacks is not taken; none: drawn by its hatch kind again
    let _ = app.material_update(MaterialMessage::Sign(Some("openaec-99".into())));
    assert_eq!(app.library.material("timber").unwrap().sign, None);
    let _ = app.material_update(MaterialMessage::Sign(Some("openaec-12-oak".into())));
    let _ = app.material_update(MaterialMessage::Sign(None));
    assert_eq!(app.library.material("timber").unwrap().sign, None);
    // the pane offers the hatches of the catalogue
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1100.0), app.material_pane(app.theme.palette(), Language::English));
    assert!(pane.find("Hatch of its own").is_ok());
}

#[test]
fn a_material_is_hatched_by_the_chosen_standard() {
    use bim_library::MaterialHatch;
    let mut app = App::default();
    let _ = app.material_update(MaterialMessage::Pick("timber".into()));
    let pattern = |app: &App| crate::hatching::cut_pattern(&app.library, app.library.material("timber").unwrap()).expect("timber has a hatch");
    let coloured = pattern(&app);
    assert_eq!(coloured.fill, bim_library::hatch::hatch("openaec-12").unwrap().fill, "the suite's own standard is the chosen one");
    // NEN 47 chosen: the same sign, in black on the paper
    let _ = app.material_update(MaterialMessage::Standard("nen47".into()));
    assert_eq!(app.library.hatch_standard().map(|s| s.key.as_str()), Some("nen47"));
    let black = pattern(&app);
    assert_eq!((black.fill, black.grids.clone()), (None, coloured.grids.clone()));
    assert!(app.library.material("timber").unwrap().hatches.is_empty(), "choosing a standard names nothing");
    // its own hatch under it, drawn from 1 : 100, and nothing on a smaller drawing
    let _ = app.material_update(MaterialMessage::Cut(Some("nen47-13".into())));
    let _ = app.material_update(MaterialMessage::Face(Some("nen47-14".into())));
    let _ = app.material_update(MaterialMessage::From("1 : 100".into()));
    assert_eq!(app.library.material_hatch("timber"), Some(MaterialHatch { cut: Some("nen47-13".into()), face: Some("nen47-14".into()), from: 100.0, below: Below::Fill, ..MaterialHatch::default() }));
    let own = pattern(&app);
    assert_eq!((own.from, own.below), (100.0, Some(app.library.material("timber").unwrap().colour)), "a hatch without a colour leaves the material's");
    assert_eq!((own.clone().at(100.0), own.clone().at(200.0).grids.len(), own.clone().at(200.0).fill), (own.clone(), 0, own.below));
    let _ = app.material_update(MaterialMessage::Below(Below::Nothing));
    assert_eq!(pattern(&app).at(200.0).look().0, [255; 3], "the paper");
    // what is no scale or no hatch is not taken; what was typed stays in its field
    let _ = app.material_update(MaterialMessage::From("often".into()));
    let _ = app.material_update(MaterialMessage::Cut(Some("nen47-999".into())));
    assert_eq!((app.library.material_hatch("timber").map(|h| (h.cut, h.from)), app.material_view.from.as_deref()), (Some((Some("nen47-13".into()), 100.0)), Some("often")));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1500.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Hatch by standard").is_ok() && pane.find("Face seen").is_ok() && pane.find("Hatched from scale 1 :").is_ok() && pane.find("On a smaller drawing").is_ok() && pane.find("By the material's sign").is_ok());
        assert!(pane.find("Name of the standard").is_err(), "NEN 47 keeps its name");
    }
    // the other standard still has what the sign gives
    let _ = app.material_update(MaterialMessage::Standard("openaec".into()));
    assert_eq!((pattern(&app), app.material_view.from.clone()), (coloured.clone(), None));
    // a standard of the project: a copy of the chosen one, chosen and named
    let _ = app.material_update(MaterialMessage::Standard("nen47".into()));
    let _ = app.material_update(MaterialMessage::AddStandard);
    assert_eq!(app.library.hatch_standards.iter().map(|s| (s.key.as_str(), s.chosen)).collect::<Vec<_>>(), [("openaec", false), ("nen47", false), ("own-standard", true)]);
    assert_eq!(app.library.material_hatch("timber").and_then(|h| h.cut).as_deref(), Some("nen47-13"), "what the materials name comes along");
    let _ = app.material_update(MaterialMessage::StandardNamed("Bureau ".into()));
    assert_eq!(app.library.hatch_standard().map(|s| s.name(Lang::Nl)), Some("Bureau"));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1500.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Name of the standard").is_ok());
    }
    // by the material's sign again under the project's standard; NEN 47 keeps its own
    let _ = app.material_update(MaterialMessage::Usual);
    assert_eq!(app.library.material_hatch("timber"), Some(MaterialHatch { cut: Some("nen47-12".into()), ..MaterialHatch::default() }));
    let _ = app.material_update(MaterialMessage::Standard("nen47".into()));
    let _ = app.material_update(MaterialMessage::StandardNamed("Other".into()));
    assert_eq!((app.library.material_hatch("timber").and_then(|h| h.cut).as_deref(), app.library.hatch_standard().map(|s| s.name(Lang::En))), (Some("nen47-13"), Some("NEN 47")));
    // the model's parts take the hatch of the chosen standard
    let parts = crate::hatching::part_materials(&app.library);
    let timber = parts.iter().find(|part| part.name == "timber").expect("timber");
    assert_eq!(timber.pattern.as_ref().map(|p| p.from), Some(100.0));
}

#[test]
fn a_material_is_hatched_with_lines_of_its_own_and_by_a_standard_of_another_country() {
    use crate::app::kinds::library::materials::{HatchSide, LineField};
    let mut app = App::default();
    let _ = app.update(Message::Material(MaterialMessage::Pick("timber".into())));
    // ISO 128 is offered, and held once it is chosen
    assert_eq!(app.library.hatch_standards.len(), 2);
    let _ = app.update(Message::Material(MaterialMessage::Standard("iso128".into())));
    assert_eq!(app.library.hatch_standard().map(|s| s.key.as_str()), Some("iso128"));
    assert_eq!(crate::hatching::by_kind(&app.library), bim_library::DrawingStandard::Iso128);
    let _ = app.update(Message::Undo);
    assert_eq!((app.library.hatch_standards.len(), app.library.hatch_standard().map(|s| s.key.as_str())), (2, Some("openaec")));
    // lines of its own, typed: each field one step
    let _ = app.update(Message::Material(MaterialMessage::Pick("timber".into())));
    let _ = app.update(Message::Material(MaterialMessage::OwnLines(HatchSide::Cut)));
    let own = |app: &App| app.library.material_hatch("timber").and_then(|h| h.lines);
    let first = own(&app).expect("lines to start with");
    assert!(first.spacing > 0.0 && first.line != first.fill, "{first:?}");
    for typed in ["1", "12", "120"] {
        let _ = app.update(Message::Material(MaterialMessage::Lines(HatchSide::Cut, LineField::Spacing, typed.into())));
    }
    let _ = app.update(Message::Material(MaterialMessage::Lines(HatchSide::Cut, LineField::Colour, "#102030".into())));
    let _ = app.update(Message::Material(MaterialMessage::Lines(HatchSide::Cut, LineField::Pair, "20".into())));
    let _ = app.update(Message::Material(MaterialMessage::Crossed(HatchSide::Cut, true)));
    assert_eq!(own(&app).map(|p| (p.spacing, p.line, p.pair, p.crossed)), Some((0.12, [16, 32, 48], 0.02, true)));
    let drawn = crate::hatching::cut_pattern(&app.library, app.library.material("timber").unwrap()).unwrap();
    assert_eq!((drawn.line, drawn.grids.len()), ([16, 32, 48], 2));
    // what is no value stays in its field
    let _ = app.update(Message::Material(MaterialMessage::Lines(HatchSide::Cut, LineField::Spacing, "wide".into())));
    assert_eq!((own(&app).map(|p| p.spacing), app.material_view.lines.clone()), (Some(0.12), Some((HatchSide::Cut, LineField::Spacing, "wide".into()))));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1900.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Line colour").is_ok() && pane.find("Spacing (mm)").is_ok() && pane.find("Crossed").is_ok());
    }
    let _ = app.update(Message::Undo);
    assert_eq!(own(&app).map(|p| (p.crossed, p.pair)), Some((false, 0.02)));
    for _ in 0..3 {
        let _ = app.update(Message::Undo);
    }
    assert_eq!(own(&app), Some(first), "what was typed in a field in one go is one step");
    // a hatch of the catalogue takes their place
    let _ = app.update(Message::Material(MaterialMessage::Pick("timber".into())));
    let _ = app.update(Message::Material(MaterialMessage::Cut(Some("nen47-13".into()))));
    assert_eq!(app.library.material_hatch("timber").map(|h| (h.cut.as_deref() == Some("nen47-13"), h.lines)), Some((true, None)));
}

#[test]
fn the_physics_of_a_material_are_typed_and_taken_with_a_source_and_a_date() {
    let mut app = App::default();
    let _ = app.material_update(MaterialMessage::Pick("timber".into()));
    let physics = |app: &App| app.library.physics("timber").map(|(p, o)| (p.conductivity, p.density, p.fire_class, o.source.clone(), o.date.clone()));
    // a value alone is not taken: it needs a source and a date, and the pane says so
    let _ = app.material_update(MaterialMessage::Property(Prop::Conductivity, "0,13".into()));
    assert_eq!((physics(&app), app.material_view.props_refused.is_some()), (None, true));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Physics").is_ok() && pane.find("Conductivity λ (W/mK)").is_ok() && pane.find("Fire class").is_ok() && pane.find("Not taken. (Not an aspect: it needs a source.)").is_ok());
    }
    let _ = app.material_update(MaterialMessage::Property(Prop::Source, "the maker".into()));
    assert!(app.material_view.props_refused.is_some());
    let _ = app.material_update(MaterialMessage::Property(Prop::Date, "2026-11-23".into()));
    assert_eq!((physics(&app), app.material_view.props_refused.clone()), (Some((Some(0.13), None, None, "the maker".to_string(), "2026-11-23".to_string())), None));
    // more values; what is no value stays in its field and what was taken stays
    let _ = app.material_update(MaterialMessage::Property(Prop::Density, "460".into()));
    let _ = app.material_update(MaterialMessage::Property(Prop::Fire, "D-s2,d0".into()));
    let _ = app.material_update(MaterialMessage::Property(Prop::Fire, "Z".into()));
    let _ = app.material_update(MaterialMessage::Property(Prop::Density, "heavy".into()));
    assert_eq!(physics(&app).map(|p| (p.1, p.2)), Some((Some(460.0), Some("D-s2,d0".to_string()))));
    assert_eq!((app.material_view.props.as_ref().map(|f| f[Prop::Density.at()].as_str()), app.material_view.props_refused.is_some()), (Some("heavy"), true));
    // another material shows its own fields
    let _ = app.material_update(MaterialMessage::Pick("steel".into()));
    assert_eq!((app.material_view.props.clone(), props_of(&app.library, "steel"), props_of(&app.library, "timber")[1].as_str()), (None, Default::default(), "0.13"));
}

#[test]
fn the_makers_data_of_a_material_are_typed_and_taken_with_a_source_and_a_date() {
    use crate::app::kinds::library::materials::MakerProp;
    let mut app = App::default();
    let _ = app.material_update(MaterialMessage::Pick("timber".into()));
    let item = bim_library::ifcx::material_path("timber");
    let maker = |app: &App| app.library.maker(&item).map(|(m, o)| (m.article, m.gtin, o.source.clone(), o.date.clone()));
    // data alone are not taken: they need a source and a date, and the pane says so
    let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Article, "AB-12".into()));
    assert_eq!((maker(&app), app.material_view.maker_refused.is_some()), (None, true));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Maker").is_ok() && pane.find("Article number").is_ok() && pane.find("GTIN").is_ok() && pane.find("Link").is_ok());
    }
    let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Source, "a data sheet".into()));
    let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Date, "2026-12-03".into()));
    assert_eq!((maker(&app), app.material_view.maker_refused.clone()), (Some((Some("AB-12".to_string()), None, "a data sheet".to_string(), "2026-12-03".to_string())), None));
    // a GTIN with its check digit is taken, one without stays in its field and the data stay
    let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Gtin, "4006381333931".into()));
    let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Gtin, "4006381333932".into()));
    assert_eq!(maker(&app).map(|m| m.1), Some(Some("4006381333931".to_string())));
    assert_eq!((app.material_view.maker.as_ref().map(|f| f[MakerProp::Gtin.at()].as_str()), app.material_view.maker_refused.is_some()), (Some("4006381333932"), true));
    // another material shows its own fields
    let _ = app.material_update(MaterialMessage::Pick("steel".into()));
    assert_eq!(app.material_view.maker, None);
}

#[test]
fn an_item_is_compared_with_another_of_its_kind_in_its_pane() {
    use suite_library::{compare::CompareExt, materials::MaterialMessage, LibrariesMessage};
    let mut app = App::default();
    assert!(app.compared().is_none(), "nothing is picked");
    let (a, b) = (app.library.materials[0].key.clone(), app.library.materials[1].key.clone());
    let _ = app.material_update(MaterialMessage::Pick(a.clone()));
    assert_eq!(app.compared(), Some((bim_library::compare::Kind::Material, a.clone())));
    let _ = app.libraries_update(LibrariesMessage::Beside(Some(b.clone())));
    assert_eq!(app.libraries.beside.as_deref(), Some(b.as_str()));
    let name = app.library.material(&b).unwrap().name(Lang::En).to_string();
    let rows = app.library.compare(bim_library::compare::Kind::Material, &a, &b, Lang::En);
    assert!(rows.iter().any(|r| !r.same() && r.values[1].as_deref() == Some(name.as_str())));
    // drawn, with and without the other item
    let _ = app.compare_pane(app.theme.palette(), openaec_ui::Language::English);
    let _ = app.libraries_update(LibrariesMessage::Beside(None));
    let _ = app.compare_pane(app.theme.palette(), openaec_ui::Language::Dutch);
    assert!(app.libraries.beside.is_none());
}

#[test]
fn a_type_has_a_price_of_its_own_and_the_prices_go_to_an_estimate() {
    use crate::app::Message;
    use suite_library::{buildups::BuildUpMessage, profiles::ProfileMessage};
    use suite_library::prices::{catalogue_bytes, PriceMessage, PricesExt};
    use bim_library::cost::Unit;
    let mut app = App::default();
    let wall = app.library.buildups[0].id.clone();
    let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(wall.clone())));
    let item = bim_library::ifcx::buildup_path(&wall);
    assert_eq!(app.priced_type().as_deref(), Some(item.as_str()));
    assert!(catalogue_bytes(&app.library, "2026-12-24").is_none(), "no price is made up");
    for (field, typed) in [(Price::Material, "48"), (Price::Labour, "31,5")] {
        let _ = app.update(Message::Price(PriceMessage::Typed(field, typed.into())));
    }
    assert!(app.library.cost(&item).is_none() && app.price_view.refused.is_some(), "not without a source and a date");
    for (field, typed) in [(Price::Source, "an offer"), (Price::Date, "2026-03-12")] {
        let _ = app.update(Message::Price(PriceMessage::Typed(field, typed.into())));
    }
    assert_eq!(app.library.cost(&item).map(|(c, o)| (c.unit, c.unit_price(), o.source.clone())), Some((Unit::SquareMetre, 79.5, "an offer".to_string())));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.price_pane(app.theme.palette(), Language::English));
        assert!(pane.find("79.50 EUR/m²").is_ok() && pane.find("Remove the price").is_ok() && pane.find("Save all prices for an estimate…").is_ok());
    }
    // the catalogue has an article for each part of the price
    let (bytes, taken, left) = catalogue_bytes(&app.library, "2026-12-24").unwrap();
    let catalogue: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!((catalogue["resources"].as_array().map(Vec::len), catalogue["version"].as_str(), taken, left), (Some(2), Some("2026-12-24"), 1, 0));
    // a linear type is priced per metre, and what was typed for the wall is not its price
    let beam = app.library.linear_types[0].id.clone();
    let _ = app.update(Message::Profile(ProfileMessage::Pick(beam.clone())));
    let line = bim_library::ifcx::linear_type_path(&beam);
    assert_eq!((app.priced_type().as_deref(), app.typed_price(&line).1, app.typed_price(&line).0[Price::Material.at()].as_str()), (Some(line.as_str()), Unit::Metre, ""));
    // taken away in one step, and that step taken back
    let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(wall)));
    let _ = app.update(Message::Price(PriceMessage::Remove));
    assert!(app.library.cost(&item).is_none());
    let _ = app.update(Message::Undo);
    assert_eq!(app.library.cost(&item).map(|(c, _)| c.unit_price()), Some(79.5));
}

#[test]
fn the_price_of_a_material_is_typed_and_taken_with_a_source_and_a_date() {
    use bim_library::cost::Unit;
    let mut app = App::default();
    let _ = app.material_update(MaterialMessage::Pick("timber".into()));
    let item = bim_library::ifcx::material_path("timber");
    let cost = |app: &App| app.library.cost(&item).map(|(c, o)| (c.unit, c.unit_price(), c.verified, c.index.map(|i| i.value), o.source.clone(), o.region.clone()));
    // parts alone are not taken: a price needs a source and a date
    let _ = app.material_update(MaterialMessage::Priced(Price::Material, "450".into()));
    let _ = app.material_update(MaterialMessage::Priced(Price::Labour, "12,5".into()));
    assert_eq!((cost(&app), app.material_view.price_refused.is_some()), (None, true));
    let _ = app.material_update(MaterialMessage::Priced(Price::Source, "an offer".into()));
    let _ = app.material_update(MaterialMessage::Priced(Price::Date, "2026-03-12".into()));
    assert_eq!((cost(&app), app.material_view.price_refused.clone()), (Some((Unit::CubicMetre, 462.5, false, None, "an offer".to_string(), None)), None));
    // its unit, its region, its index and whether it is verified
    let _ = app.material_update(MaterialMessage::PriceUnit(Unit::Metre));
    let _ = app.material_update(MaterialMessage::Priced(Price::Region, "NL".into()));
    let _ = app.material_update(MaterialMessage::Priced(Price::IndexName, "BDB".into()));
    assert!(app.material_view.price_refused.is_some(), "an index needs its value");
    let _ = app.material_update(MaterialMessage::Priced(Price::IndexValue, "120".into()));
    let _ = app.material_update(MaterialMessage::PriceVerified(true));
    assert_eq!(cost(&app), Some((Unit::Metre, 462.5, true, Some(120.0), "an offer".to_string(), Some("NL".to_string()))));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2200.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Costs").is_ok() && pane.find("Price per").is_ok() && pane.find("Source of the price").is_ok() && pane.find("462.50 EUR/m").is_ok() && pane.find("Remove the price").is_ok());
    }
    // what is no number stays in its field and what was taken stays
    let _ = app.material_update(MaterialMessage::Priced(Price::Material, "much".into()));
    assert_eq!((cost(&app).map(|c| c.1), app.material_view.price_refused.is_some()), (Some(462.5), true));
    // the fields of a material read back what the library has; taken away, nothing is left
    assert_eq!(price_of(&app.library, "timber").0[Price::Labour.at()], "12.5");
    let _ = app.material_update(MaterialMessage::PriceRemove);
    assert_eq!((cost(&app), app.material_view.price.clone(), price_of(&app.library, "timber").0[Price::Currency.at()].as_str()), (None, None, "EUR"));
}

#[test]
fn the_project_says_the_level_of_detail_its_drawings_show_at() {
    use bim_library::detail::Detail;
    let mut app = App::default();
    let _ = app.material_update(MaterialMessage::Pick("timber".into()));
    let timber = app.library.material("timber").unwrap().clone();
    let hatched = |app: &App| crate::hatching::cut_pattern(&app.library, &timber).is_some_and(|p| !p.grids.is_empty() || p.fill.is_some() || p.solid);
    assert!(hatched(&app) && app.library.shown_detail() == Detail::D350);
    let _ = app.material_update(MaterialMessage::Detail(Detail::D200));
    assert!(!hatched(&app) && app.library.detail == Some(Detail::D200));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Level of detail of the project").is_ok());
    }
    let _ = app.material_update(MaterialMessage::Detail(Detail::D500));
    assert!(hatched(&app));
}

#[test]
fn a_material_has_a_grade_and_a_timber_class_says_what_it_bears() {
    let mut app = App::default();
    let _ = app.material_update(MaterialMessage::Pick("timber".into()));
    let _ = app.material_update(MaterialMessage::Graded(" C24 ".into()));
    assert_eq!(app.library.material("timber").unwrap().grade.as_deref(), Some("C24"));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Grade").is_ok() && pane.find("fm,k 24 · ft,0,k 14 · fc,0,k 21 · fv,k 4 N/mm²").is_ok() && pane.find("E0,mean 11000 · Gmean 690 N/mm² · ρk 350 kg/m³").is_ok());
    }
    // of a timber class the pane also has the factor and the standard
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("γM 1.3").is_ok() && pane.find("EN 338, as Project Ocondat has it").is_ok());
        assert!(pane.find("The values are taken from the source named.").is_ok() && pane.find("Not checked in the standard: check them before use in a calculation.").is_ok());
    }
    // a class of concrete, of steel: its values, its factor, the standard and the table
    let _ = app.material_update(MaterialMessage::Graded("c20/25".into()));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("fck 20 · fck,cube 25 · fcm 28 · fctm 2.2 · fctk,0.05 1.5 · fctk,0.95 2.9 · Ecm 30000 N/mm²").is_ok() && pane.find("γC 1.5").is_ok() && pane.find("EN 1992-1-1:2004, table 3.1").is_ok());
        assert!(pane.find("No strength class of a standard: it has no values.").is_err());
    }
    // a grade no standard has is kept as it is typed, and the pane says it has no values
    let _ = app.material_update(MaterialMessage::Graded("C25/35".into()));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("No strength class of a standard: it has no values.").is_ok());
    }
    // picked from the list: the class's own name is the grade
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Class of a standard").is_ok());
    }
    assert_eq!((family_name(bim_library::Family::Bolt, Language::English), family_name(bim_library::Family::Reinforcement, Language::Dutch)), ("bolts", "betonstaal"));
    // a grade that is no timber class is kept as it is typed; an empty one is none
    let _ = app.material_update(MaterialMessage::Graded("S355".into()));
    assert_eq!((app.library.material("timber").unwrap().grade.as_deref(), app.library.material("timber").unwrap().timber_grade()), (Some("S355"), None));
    let _ = app.material_update(MaterialMessage::Graded("  ".into()));
    assert_eq!(app.library.material("timber").unwrap().grade, None);
}

#[test]
fn a_concrete_names_its_exposure_classes_and_the_pane_says_when_it_is_too_weak() {
    let mut app = App::default();
    let pane = |app: &App, find: &str| crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.material_pane(app.theme.palette(), Language::English)).find(find).is_ok();
    // of a material that is no concrete the pane has no exposure classes
    let _ = app.material_update(MaterialMessage::Pick("timber".into()));
    assert!(!pane(&app, "Exposure classes") && !pane(&app, "XC4"));
    // a concrete has every class to set
    let _ = app.material_update(MaterialMessage::Pick("concrete".into()));
    assert!(pane(&app, "Exposure classes") && pane(&app, "X0") && pane(&app, "XC4") && pane(&app, "XA3"));
    assert!(!pane(&app, "XC4 · carbonation: wet and dry in turn · C30/37"));
    let _ = app.material_update(MaterialMessage::Exposed("XF1".into(), true));
    let _ = app.material_update(MaterialMessage::Exposed("XC4".into(), true));
    assert_eq!(app.library.material("concrete").unwrap().exposure, ["XC4", "XF1"]);
    assert!(pane(&app, "XC4 · carbonation: wet and dry in turn · C30/37") && pane(&app, "XF1 · freezing and thawing: moderately saturated, without de-icing salt · C30/37"));
    // without a strength class nothing is said of its strength; with one that is too low it is
    assert!(!pane(&app, "Too weak for XC4: C30/37 (EN 1992-1-1, table E.1N)"));
    let _ = app.material_update(MaterialMessage::Graded("C20/25".into()));
    assert!(pane(&app, "Too weak for XC4: C30/37 (EN 1992-1-1, table E.1N)"));
    let _ = app.material_update(MaterialMessage::Graded("C30/37".into()));
    assert!(!pane(&app, "Too weak for XC4: C30/37 (EN 1992-1-1, table E.1N)"));
    // in Dutch the classes are said in Dutch
    {
        let mut dutch = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.material_pane(app.theme.palette(), Language::Dutch));
        assert!(dutch.find("Milieuklassen").is_ok() && dutch.find("XC4 · carbonatatie: afwisselend nat en droog · C30/37").is_ok());
    }
    // set off again, and a name that is no class changes nothing
    let _ = app.material_update(MaterialMessage::Exposed("XC4".into(), false));
    let _ = app.material_update(MaterialMessage::Exposed("XQ1".into(), true));
    assert_eq!(app.library.material("concrete").unwrap().exposure, ["XF1"]);
    // a material that is no concrete but named a class in its file still shows it
    let _ = app.material_update(MaterialMessage::Pick("timber".into()));
    let _ = app.material_update(MaterialMessage::Exposed("XC1".into(), true));
    assert!(pane(&app, "XC1 · carbonation: dry or always wet · C20/25"));
    // the families that came with prestressing steel, aluminium and mortar have a name
    assert_eq!(bim_library::Family::ALL.map(|f| family_name(f, Language::Dutch)), ["beton", "constructiestaal", "betonstaal", "voorspanstaal", "bouten", "aluminium", "metselmortel", "hout"]);
}

#[test]
fn the_dutch_library_has_the_materials_of_ocondat() {
    let mut app = App::default();
    let _ = app.libraries_update(LibrariesMessage::Country(suite_library::Country::Netherlands));
    let dutch = app.shelf(Shelf::Netherlands).clone();
    for key in ["spruce", "bluestone", "steel-s355", "concrete-c20-25", "stone-wool", "reed"] {
        assert!(dutch.material(key).is_some(), "{key}");
    }
    assert!(dutch.materials.len() > 100);
    // one of them is edited as a copy in the project, with its hatch
    let _ = app.material_update(MaterialMessage::Copy(Shelf::Netherlands, "bluestone".into()));
    assert_eq!(app.library.material("bluestone").and_then(|m| m.sign.as_deref()), Some("openaec-9-bluestone"));
}

#[test]
fn a_material_is_named_coloured_and_hatched() {
    let mut app = App::default();
    let materials = app.library.materials.len();
    // a material more: grey, the general hatch, picked to be edited
    let _ = app.material_update(MaterialMessage::Add);
    let key = app.material_view.picked.clone().expect("the new material is picked");
    let material = |app: &App| app.library.material(&key).unwrap().clone();
    assert_eq!((app.library.materials.len(), key.as_str(), material(&app).hatch), (materials + 1, "own-material-1", HatchKind::Generic));
    // its name in a language, as it is typed; a name cannot be empty, its field can
    let _ = app.material_update(MaterialMessage::Named(Lang::Nl, "leem ".into()));
    assert_eq!((material(&app).name(Lang::Nl), material(&app).name(Lang::En)), ("leem", "new material"));
    assert_eq!(app.material_view.name, Some((Lang::Nl, "leem ".to_string())), "what was typed stays in its field");
    let _ = app.material_update(MaterialMessage::Named(Lang::En, "loam".into()));
    let _ = app.material_update(MaterialMessage::Named(Lang::En, String::new()));
    assert_eq!((material(&app).name(Lang::En), app.material_view.name.clone()), ("loam", Some((Lang::En, String::new()))));
    // its colour: typed in full, or a channel at a time
    let _ = app.material_update(MaterialMessage::Hex("#a0522d".into()));
    assert_eq!(material(&app).colour, [160, 82, 45]);
    let _ = app.material_update(MaterialMessage::Hex("#a05".into()));
    assert_eq!((material(&app).colour, app.material_view.hex.as_deref()), ([160, 82, 45], Some("#a05")), "not before it is a colour");
    let _ = app.material_update(MaterialMessage::Channel(2, 0));
    let _ = app.material_update(MaterialMessage::Shown);
    assert_eq!((material(&app).colour, app.material_view.hex.clone()), ([160, 82, 0], None));
    // its hatch, and its key as it was
    let _ = app.material_update(MaterialMessage::Hatch(HatchKind::Brick));
    assert_eq!((material(&app).hatch, material(&app).key), (HatchKind::Brick, key.clone()));
    // a copy to change, told apart by its names, and gone again
    let _ = app.material_update(MaterialMessage::Duplicate);
    let copy = app.material_view.picked.clone().unwrap();
    assert_ne!(copy, key);
    assert_eq!((app.library.material(&copy).unwrap().name(Lang::Nl), app.library.material(&copy).unwrap().colour), ("leem 2", [160, 82, 0]));
    let _ = app.material_update(MaterialMessage::Remove);
    assert!(app.library.material(&copy).is_none() && app.material_view.picked.is_none() && app.library.material(&key).is_some());
}

#[test]
fn a_material_a_type_is_made_of_is_not_removed() {
    let mut app = App::default();
    // concrete: build-ups and columns are made of it
    let [buildups, linear, ..] = users(&app.library, "concrete");
    assert!(buildups > 0 && linear > 0);
    let _ = app.material_update(MaterialMessage::Pick("concrete".into()));
    let _ = app.material_update(MaterialMessage::Remove);
    assert!(app.library.material("concrete").is_some());
    assert_eq!(app.material_view.in_use, Some(users(&app.library, "concrete").iter().sum()));
    // every type still checks, and a change takes the remark away
    assert!(app.library.buildups.iter().all(|b| b.check(&app.library.materials).is_ok()));
    let _ = app.material_update(MaterialMessage::Hatch(HatchKind::Concrete));
    assert_eq!(app.material_view.in_use, None);
    // one no type is made of goes
    let _ = app.material_update(MaterialMessage::Add);
    let key = app.material_view.picked.clone().unwrap();
    assert_eq!(users(&app.library, &key), [0; 7]);
    let _ = app.material_update(MaterialMessage::Remove);
    assert!(app.library.material(&key).is_none());
}

#[test]
fn a_material_of_another_library_is_edited_as_a_copy_under_its_key() {
    let mut app = App::default();
    // one the project has not got: it comes under the key it had
    let other = Material::new("rammed-earth", Names::same("stampleem"), HatchKind::Generic, [150, 110, 80]);
    let mut from = Library::default();
    from.add_material(other.clone()).unwrap();
    assert_eq!(copy(&mut app.library, &from, "rammed-earth").as_deref(), Ok("rammed-earth"));
    assert_eq!(app.library.material("rammed-earth"), Some(&other));
    // one the project has: its own is the one edited, and there is no second
    let materials = app.library.materials.len();
    let _ = app.libraries_update(LibrariesMessage::Search("concrete".into()));
    let _ = app.material_update(MaterialMessage::Copy(Shelf::General, "concrete".into()));
    assert_eq!((app.library.materials.len(), app.material_view.picked.as_deref()), (materials, Some("concrete")));
    assert_eq!((app.libraries.source, app.libraries.query.as_str()), (Source::Project, ""));
    // the right pane edits what was picked last: a material, a build-up or a linear type
    let wall = app.library.buildups[0].id.clone();
    let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Pick(wall.clone()));
    assert_eq!((app.material_view.picked.clone(), app.buildup_view.picked.clone()), (None, Some(wall)));
    let _ = app.material_update(MaterialMessage::Pick("steel".into()));
    assert_eq!((app.material_view.picked.as_deref(), app.buildup_view.picked.clone(), app.profile_view.picked.clone()), (Some("steel"), None, None));
    let column = app.library.linear_types[0].id.clone();
    let _ = app.profile_update(suite_library::profiles::ProfileMessage::Pick(column.clone()));
    assert_eq!((app.material_view.picked.clone(), app.profile_view.picked.clone()), (None, Some(column)));
}

#[test]
fn the_project_page_shows_the_materials_and_the_pane_edits_the_picked_one() {
    let mut app = App::default();
    let l = Language::English;
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    {
        // the project's first category: its materials, a tile each, and one to make another
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 1400.0), app.libraries_page(app.theme.palette(), l));
        assert!(page.find("Materials").is_ok() && page.find("+ Material").is_ok() && page.find("brickwork").is_ok() && page.find("PIR insulation").is_ok());
    }
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 800.0), app.material_pane(app.theme.palette(), l));
        assert!(pane.find("Pick a material on the page to edit it.").is_ok());
    }
    let _ = app.material_update(MaterialMessage::Pick("brick".into()));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.material_pane(app.theme.palette(), l));
    assert!(pane.find("IfcMaterial · brick").is_ok() && pane.find("Nederlands").is_ok() && pane.find("Français").is_ok());
    // the hatches to pick from, named after the general library's materials, and what is
    // made of it
    assert!(pane.find("sand-lime brick").is_ok() && pane.find("air cavity").is_ok() && pane.find("Used by").is_ok() && pane.find("Duplicate").is_ok());
}
