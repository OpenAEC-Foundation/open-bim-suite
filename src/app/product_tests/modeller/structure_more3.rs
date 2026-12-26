#![allow(dead_code)]
use crate::app::ext::*;
use crate::document::{Align, Note, NOTE_HEIGHT};
use bim_core::{LinearDef, Model, Shape};


use bim_core::{Element, ProfileDef, TileGrid};

use glam::DVec3;

fn model() -> Model {
    let grid = TileGrid::default();
    let mut model = Model::new(grid);
    let mut add = |name: &str, grade: Option<&str>, start: DVec3, end: DVec3, profile: ProfileDef| {
        let mut e = Element::in_project(&grid, name, Some("ground".into()), Shape::Linear(LinearDef { start, end, profile, roll: 0.0, role: Default::default() }));
        e.grade = grade.map(str::to_string);
        model.add(e).unwrap()
    };
    let pile = |x: f64, y: f64| (DVec3::new(x, y, -18.93), DVec3::new(x, y, -0.93));
    let round = || ProfileDef::Circle { diameter: 0.3 };
    // two rows of piles, given out of order
    for (x, y) in [(6.0, 0.0), (0.0, 5.0), (0.0, 0.0), (6.0, 5.02)] {
        let (a, b) = pile(x, y);
        add("Pile", Some("C35/45"), a, b, round());
    }
    // a foundation beam over the lower row, its top 430 under the level, drawn from right to left
    add("Beam", Some("C30/37"), DVec3::new(6.0, 0.0, -0.68), DVec3::new(0.0, 0.0, -0.68), ProfileDef::Rectangle { width: 0.4, height: 0.5 });
    // a beam running up the sheet and a column standing on the level
    add("Beam", None, DVec3::new(3.0, 0.0, 2.6), DVec3::new(3.0, 5.0, 2.6), ProfileDef::Rectangle { width: 0.2, height: 0.4 });
    add("Column", Some("S355"), DVec3::new(3.0, 2.0, 0.0), DVec3::new(3.0, 2.0, 3.0), ProfileDef::steel("HEA 200").unwrap());
    model
}

#[test]
fn grouped_pile_legend_migrates_changes_members_and_reopens() {
    use crate::app::App;
    use crate::document::{PlanKind, PlanView};
    use crate::loaders::{load_with, Progress, Source};
    use serde_json::json;
    use std::sync::Arc;

    let mut app = App::default();
    app.new_model("Ground");
    let level = app.document.levels()[0].path.clone();
    let view = app.document.add_plan_of(&level, PlanKind::Structural, "Legenda").unwrap();
    let sheet = app.document.add_sheet("Fundering");
    app.document.place_plan(&sheet, &view).unwrap();
    let grid = app.modeller.model.grid;
    let pile = |x| Element::in_project(&grid, "T1 object", Some(level.clone()), Shape::Linear(LinearDef { role: Default::default(),
        start: DVec3::new(x, 0.0, 0.5), end: DVec3::new(x, 0.0, 4.5),
        profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0,
    }));
    let a = app.modeller.model.add(pile(2.0)).unwrap();
    let b = app.modeller.model.add(pile(8.0)).unwrap();
    app.document.set_plan_tags(|p| {
        p.crop = Some(([1000.0, 990.0], [1010.0, 1000.0]));
        p.presentation = json!({"origin":[0,0], "legend":{"source":"openaec::element","symbolSource":"pile profile",
            "elementIds":[b.0,a.0], "rows":[{"type":"T1","count":2}]}});
        p.layers.insert("IfcColumn".into(), false);
        p.lines.push([[0.0, 0.0], [10.0, 0.0]]);
        for (i, text) in ["Legenda", "Type", "Symbool", "Schacht [mm]", "Aantal", "Lengte [m]", "Punt [m NAP]", "Kop [m NAP]",
            "T1", "300 × 300", "2", "4,00", "+0,50", "+4,50", "Paalnummers 01 t/m 02. Toelichting"].into_iter().enumerate() {
            p.notes.push(Note { rule: None, at: [1000.0, 1000.0-i as f64*0.4], text: text.into(), size: NOTE_HEIGHT, angle: 0.0,
                align: Align::Left, level: false, face: Default::default(), ty: None });
        }
        (vec![], vec![])
    });
    app.show_modelled();
    let counts = |p: &PlanView| p.presentation["legend"]["rows"].as_array().unwrap().iter()
        .map(|r| (r["type"].as_str().unwrap().to_owned(), r["count"].as_u64().unwrap())).collect::<std::collections::BTreeMap<_,_>>();
    let p = app.document.plan(&view).unwrap();
    assert_eq!(counts(p)["T1"], 2);
    assert_eq!(p.layers["IfcPile"], false);
    assert!(p.lines.is_empty());
    assert_eq!(p.notes.len(), 1);
    assert_eq!(p.notes[0].text, "Toelichting");
    assert_eq!(app.modeller.model.get(b).unwrap().pile_number(), Some(1));
    assert_eq!(app.modeller.model.get(a).unwrap().pile_number(), Some(2));

    let mut changed = app.modeller.model.get(a).unwrap().clone();
    let Shape::Linear(l) = &mut changed.shape else { unreachable!() };
    l.profile = ProfileDef::Catalogue { designation: "Rond".into(), shape: bim_library::ProfileShape::Circle { diameter: 0.4 } };
    app.modeller.model.replace(changed.clone()).unwrap();
    app.show_modelled();
    let p = app.document.plan(&view).unwrap();
    assert_eq!((counts(p)["T1"], counts(p)["Rond"]), (1, 1));
    assert!(p.tags.iter().any(|n| n.text == "Ø400"));
    assert!(p.tags.iter().any(|n| n.text == "+4,50"));
    let new = app.modeller.model.add(changed).unwrap();
    app.show_modelled();
    assert_eq!(counts(app.document.plan(&view).unwrap())["Rond"], 2);
    app.modeller.model.remove(b);
    app.show_modelled();
    let p = app.document.plan(&view).unwrap();
    assert_eq!(counts(p).into_values().collect::<Vec<_>>(), vec![2]);
    let (lo, hi) = p.crop.unwrap();
    assert_eq!((lo[0], hi[1]), (1000.0, 1000.0));
    for n in p.notes.iter().chain(&p.tags) { assert!(n.at[0] >= lo[0] && n.at[0] <= hi[0] && n.at[1] >= lo[1] && n.at[1] <= hi[1]); }
    let encoded = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "piles.ifcx").unwrap();
    let source = Source::Bytes { name: "piles.ifcx".into(), data: Arc::new(encoded) };
    let mut back = App::default();
    back.set_model(Arc::new(load_with(&source, &Progress::default()).unwrap()));
    let restored = back.document.plan(&view).unwrap();
    assert_eq!(restored.presentation, p.presentation);
    assert_eq!(restored.tags, p.tags);
    assert_eq!(restored.symbols, p.symbols);
    assert_eq!(restored.notes, p.notes);
    assert_eq!(back.document.sheet(&sheet).unwrap().views[0].plan, view);
    assert_eq!(back.modeller.model.get(new).unwrap().pile_number(), Some(3));
}

#[test]
fn pile_legend_groups_free_profiles_independently_of_object_names_and_fits_every_row() {
    use crate::app::App;
    let mut app = App::default();
    app.new_model("Ground");
    let level = app.document.levels()[0].path.clone();
    let grid = app.modeller.model.grid;
    for (i, length) in [2.0, 2.0, 3.0, 4.0, 5.0].into_iter().enumerate() {
        let mut pile = Element::in_project(&grid, format!("Paal {i}"), Some(level.clone()), Shape::Linear(LinearDef { role: Default::default(),
            start: DVec3::new(i as f64, 0.0, -length), end: DVec3::new(i as f64, 0.0, 0.0),
            profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0,
        }));
        pile.kind_data.pile_mut().number = Some(0);
        app.modeller.model.add(pile).unwrap();
    }
    app.show_modelled();
    let path = app.add_pile_legend(&level, "Legenda").unwrap();
    let plan = app.document.plan(&path).unwrap();
    let rows = plan.presentation["legend"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|r| r["type"] == "Ø300"));
    assert_eq!(rows[0]["count"], 2);
    let (lo, hi) = plan.crop.unwrap();
    for [x,y] in plan.symbols.iter().flatten() {
        assert!((lo[0]..=hi[0]).contains(x) && (lo[1]..=hi[1]).contains(y));
    }
}

#[test]
fn a_pile_legend_counts_the_piles_by_length_and_a_pile_plan_leaves_the_columns_unnamed() {
    use crate::app::{App, Message};
    use crate::document::{PileLegendField, PlanKind};
    let mut app = App::default();
    app.new_model("Ground");
    let level = app.document.levels()[0].path.clone();
    let square = |side: f64| ProfileDef::Rectangle { width: side, height: side };
    // three of 350, of which two up to 8 m, and one of 450
    for (i, (side, length)) in [(0.35, 7.93), (0.35, 7.83), (0.35, 8.43), (0.45, 8.0)].into_iter().enumerate() {
        let x = i as f64 * 3.0;
        let shape = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(x, 0.0, -0.5 - length), end: DVec3::new(x, 0.0, -0.5), profile: square(side), roll: 0.3 });
        let id = app.add_element("Pile", Some(level.clone()), shape).unwrap();
        let mut pile = app.modeller.model.get(id).unwrap().clone();
        pile.kind_data.pile_mut().number = Some(i as u64 + 1);
        app.modeller.model.insert(pile);
    }
    // on the piles a cap, on that a column
    for (side, from, to) in [(1.2, -0.5, 0.0), (0.4, 0.0, 3.0)] {
        let shape = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, from), end: DVec3::new(0.0, 0.0, to), profile: square(side), roll: 0.0 });
        app.add_element("Column", Some(level.clone()), shape).unwrap();
    }
    app.show_modelled();
    let plan = app.document.add_plan_of(&level, PlanKind::StructuralUp, "piles").unwrap();
    let path = app.add_pile_legend(&level, "Legend").unwrap();
    app.tag_plans();
    let said = |app: &App, path: &str| app.document.view_tags(path).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
    let names = said(&app, &plan);
    assert!(!names.iter().any(|t| t.contains("400")), "{names:?}");
    assert!(["01", "02", "03", "04"].iter().all(|n| names.iter().any(|t| t == n)), "{names:?}");
    let before = said(&app, &path);
    // (what was made above is a step of its own)
    app.keep_model_history();
    let _ = app.update(Message::PileLegendField(path.as_str().into(), PileLegendField::Layout, "lengths".into()));
    let table = said(&app, &path);
    // title, the head, a row for each size, the totals and what the lengths are
    let wanted = ["Paallegenda", "Paal [mm]", "Aantal", "8,00 m", "8,50 m", "350 × 350", "3", "2", "1", "450 × 450", "1", "1", "–", "Totaal", "4", "3", "1", "Paallengte naar boven afgerond op 0,5 m."];
    assert_eq!(table, wanted);
    let view = app.document.plan(&path).unwrap();
    let (lo, hi) = view.crop.unwrap();
    assert!(view.symbols.iter().flatten().all(|[x, y]| (lo[0]..=hi[0]).contains(x) && (lo[1]..=hi[1]).contains(y)));
    assert_eq!(view.symbol_fills.len(), 2, "the slender one is marked with two triangles, the thick one is left open");
    let _ = app.update(Message::Undo);
    assert_eq!(said(&app, &path), before, "one step back");
    // the plan names the piles alone when that is picked for it, and the cap again after a step back
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    assert!(names.iter().any(|t| t.contains("1200")), "{names:?}");
    let _ = app.update(Message::ViewField(crate::app::common::view_props::ViewField::MemberNames, "piles".into()));
    let mut numbers = said(&app, &plan);
    numbers.sort();
    assert_eq!(numbers, ["01", "02", "03", "04"]);
    let _ = app.update(Message::Undo);
    assert!(said(&app, &plan).iter().any(|t| t.contains("1200")));
}
