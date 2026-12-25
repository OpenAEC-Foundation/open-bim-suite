use suite_app::app::drawings::element_drawing::*;
use crate::app::ext::*;
use crate::app::App;
use crate::document::SectionKind;
use bim_core::element::PlanarForm;
use bim_core::{Element, PlanarDef, Shape};
use glam::DVec2;
use openaec_ui::Language;

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::Message;
    use bim_core::{LinearDef, Opening, ProfileDef};
    use glam::DVec3;

    /// The lines the elevation `path` has of the model's bars, and how long one is.
    fn bars_in(app: &App, path: &str) -> Vec<crate::drawing::Segment> {
        app.element_bars(path, &Default::default(), app.document.view_scale(path).unwrap()).all()
    }
    fn long(s: &crate::drawing::Segment) -> f32 {
        (s[0][0] - s[1][0]).hypot(s[0][1] - s[1][1])
    }

    /// The rows of the table `of` ("element", "bars") on the drawings, each its cells in a line.
    fn table(app: &App, of: &str) -> Vec<String> {
        let plan = app.document.plans().iter().find(|p| p.presentation["schedule"]["of"] == of).expect("the table");
        let mut rows: Vec<(i64, String)> = Vec::new();
        for n in &plan.tags {
            let y = (n.at[1] * 1e6).round() as i64;
            match rows.iter_mut().find(|(at, _)| *at == y) {
                Some((_, row)) => *row += &format!(" | {}", n.text),
                None => rows.push((y, n.text.clone())),
            }
        }
        rows.into_iter().map(|(_, row)| row).collect()
    }

    fn wall() -> Shape {
        Shape::Planar(PlanarDef {
            form: PlanarForm::Wall { start: DVec2::new(1.0, 2.0), end: DVec2::new(7.0, 2.0), base: 0.0, height: 3.0 },
            thickness: 0.14,
            openings: vec![Opening { along: 2.0, sill: 0.9, width: 1.2, height: 1.5, framing: None }],
            build_up: None,
        })
    }

    #[test]
    fn a_wall_is_seen_from_its_right_no_deeper_than_it_is_thick() {
        let f = frame(&wall()).unwrap();
        let (from, to, depth) = f.side.unwrap();
        // drawn along +x: its right is -y
        assert!((from[1] - (2.0 - 0.09)).abs() < 1e-9 && (to[0] - 7.0).abs() < 1e-9 && (depth - 0.18).abs() < 1e-9, "{f:?}");
        assert_eq!((f.lo, f.hi), (DVec2::new(0.0, 0.0), DVec2::new(6.0, 3.0)));
        assert_eq!((f.across.clone(), f.up.clone()), (vec![2.0, 3.2], vec![0.9, 2.4]));
        assert!((f.volume - (18.0 - 1.8) * 0.14).abs() < 1e-9);
        // 6 m by 3 m fits an A3 sheet at 1 : 20; a 12 m beam needs 1 : 50
        assert_eq!((scale_for(f.hi - f.lo), scale_for(DVec2::new(12.0, 0.4)), scale_for(DVec2::new(0.3, 0.3))), (20.0, 50.0, 5.0));
    }

    #[test]
    fn a_beam_a_column_and_a_slab_have_frames_and_an_object_none() {
        let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.8), end: DVec3::new(0.0, 5.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
        let f = frame(&beam).unwrap();
        assert!((f.lo - DVec2::new(0.0, 2.6)).length() < 1e-9 && (f.hi - DVec2::new(5.0, 3.0)).length() < 1e-9 && (f.volume - 0.4).abs() < 1e-9, "{f:?}");
        let column = Shape::Linear(LinearDef { start: DVec3::new(4.0, 4.0, 0.0), end: DVec3::new(4.0, 4.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0, role: Default::default() });
        let f = frame(&column).unwrap();
        assert!((f.hi.x - f.lo.x - 0.3).abs() < 1e-9 && (f.lo.y, f.hi.y) == (0.0, 3.0) && f.sizes == [0.3, 3.0, 0.5], "{f:?}");
        let slab = Shape::Planar(PlanarDef {
            form: PlanarForm::Slab { outline: vec![DVec2::ZERO, DVec2::new(2.4, 0.0), DVec2::new(2.4, 6.0), DVec2::new(0.0, 6.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: bim_core::SlabRole::Floor, slope: None },
            thickness: 0.2,
            openings: Vec::new(),
            build_up: None,
        });
        let f = frame(&slab).unwrap();
        assert!(f.side.is_none() && (f.volume - 2.88).abs() < 1e-9, "{f:?}");
        let object = Shape::Point(bim_core::PointDef { at: DVec3::ZERO, rotation: 0.0, size: DVec3::ONE, opening: None, mirrored: false, role: Default::default() });
        assert!(frame(&object).is_none());
    }

    #[test]
    fn several_elements_give_a_sheet_for_every_mark_with_its_amount_and_its_weight() {
        let mut app = App::default();
        app.new_model("Level 0");
        let mut beam = |y: f64, long: f64, mark: &str| {
            let shape = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, y, 3.0), end: DVec3::new(long, y, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.5 }, roll: 0.0 });
            let id = app.add_element("Beam", None, shape).unwrap();
            let mut e = app.modeller.model.get(id).unwrap().clone();
            (e.mark, e.grade) = (Some(mark.into()), Some("C45/55".into()));
            app.modeller.model.edit_connected(vec![e], &[]).unwrap();
            id
        };
        let ids = [beam(0.0, 5.0, "B1"), beam(4.0, 6.0, "B2"), beam(8.0, 5.0, "B1")];
        app.show_modelled();
        app.select_modelled_all(&ids);
        assert_eq!(app.pieces_to_draw().len(), 2);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let names: Vec<&str> = app.document.sheets().iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Element drawing B1", "Element drawing B2"]);
        let said: Vec<&str> = app.document.sections().iter().find(|s| s.name.ends_with("B1")).unwrap().notes.iter().map(|n| n.text.as_str()).collect();
        // 5 x 0,4 x 0,5 m of concrete
        assert!(said.contains(&"Mark: B1 · 2×") && said.contains(&"Weight: 2500 kg"), "{said:?}");
    }

    #[test]
    fn several_members_get_one_strength_class_on_enter_as_one_step() {
        use crate::app::kinds::modeller::element_props::ElementField;
        let mut app = App::default();
        app.new_model("Level 0");
        let ids = [0.0, 4.0, 8.0].map(|y| {
            let shape = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, y, 3.0), end: DVec3::new(5.0, y, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.5 }, roll: 0.0 });
            app.add_element("Beam", None, shape).unwrap()
        });
        app.show_modelled();
        app.select_modelled_all(&ids);
        app.keep_model_history();
        let grades = |app: &App| ids.map(|id| app.modeller.model.get(id).unwrap().grade.clone());
        let before = grades(&app);
        for typed in ["C4", "C45/5", "C45/55"] {
            let _ = app.update(Message::ElementField(ElementField::Grade, typed.into()));
            assert_eq!(grades(&app), before, "not before Enter");
        }
        let _ = app.update(Message::ElementFieldDone);
        assert_eq!((grades(&app), app.selected_modelled().len()), ([(); 3].map(|_| Some("C45/55".to_string())), 3));
        let _ = app.update(Message::Undo);
        assert_eq!(grades(&app), before, "one step");
    }

    #[test]
    fn the_sheet_of_a_reinforced_mark_counts_its_bars_from_one_in_a_table() {
        let mut app = App::default();
        app.new_model("Level 0");
        let mut last = None;
        for (y, mark) in [(0.0, "B1"), (4.0, "B2")] {
            let shape = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, y, 3.0), end: DVec3::new(7.0, y, 3.0), profile: ProfileDef::Rectangle { width: 0.5, height: 0.54 }, roll: 0.0 });
            let id = app.add_element("Beam", None, shape).unwrap();
            app.select_modelled(id);
            let _ = app.update(Message::Reinforce(true));
            let mut e = app.modeller.model.get(id).unwrap().clone();
            e.mark = Some(mark.into());
            app.modeller.model.edit_connected(vec![e], &[]).unwrap();
            last = Some(id);
        }
        app.show_modelled();
        let last = last.unwrap();
        app.select_modelled(last);
        let _ = app.update(Message::ElementDrawing(Language::English));
        // the bars of the second beam count from 1 on its own sheet, in the section and in the table
        let section = app.document.sections().iter().find(|s| s.name.ends_with("Section A-A")).unwrap();
        assert!(section.notes.iter().any(|n| n.text.starts_with("(1) ")), "{:?}", section.notes);
        assert_eq!(section.scale, 20.0);
        let elevation = app.document.sections().iter().find(|s| s.name == "Reinforcement drawing B2").unwrap();
        assert!(elevation.notes.iter().all(|n| !n.text.starts_with('(') && n.text != "Bar schedule:"), "{:?}", elevation.notes);
        let table = app.document.plans().iter().find(|p| p.name == "Reinforcement drawing B2 · Bar schedule").unwrap().path.clone();
        let cells: Vec<String> = app.document.view_tags(&table).iter().map(|n| n.text.clone()).collect();
        let rows = suite_modeller::element_props::bars_of(&app.modeller.model, app.modeller.model.get(last).unwrap()).unwrap().unwrap().len();
        assert!(cells[0] == "Bar schedule" && (1..=rows).all(|n| cells.contains(&n.to_string())), "{cells:?}");
        // what it is stands in a table beside it, its mark with it
        let data = app.document.plans().iter().find(|p| p.name == "Reinforcement drawing B2 · Element data").unwrap().path.clone();
        let cells: Vec<String> = app.document.view_tags(&data).iter().map(|n| n.text.clone()).collect();
        assert!(["Mark", "B2 · 1×", "Volume"].iter().all(|t| cells.iter().any(|c| c == t)), "{cells:?}");
        let [sheet] = app.document.sheets() else { panic!() };
        assert_eq!(sheet.views.len(), 4, "the elevation, its section and the two tables");
    }

    #[test]
    fn a_reinforced_beam_is_drawn_with_its_bars_its_stirrups_and_its_section() {
        let mut app = App::default();
        app.new_model("Level 0");
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let id = app.add_element("Beam", None, beam).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let [view, section] = app.document.sections() else { panic!() };
        // nothing is drawn in it: its bars are those of the model, as thick as they are
        assert!(view.lines.is_empty() && view.shapes.is_empty());
        let elevation = view.path.clone();
        // 40 stirrups, each the two sides of its leg as high as it is
        let legs = |app: &App| bars_in(app, &elevation).iter().filter(|s| s[0][0] == s[1][0] && (long(s) - 0.432).abs() < 0.01).count();
        assert_eq!(legs(&app), 2 * 40);
        // the bars below, 16 thick, seen between the stirrups before them
        let sides = |app: &App| {
            let mut at: Vec<i32> = bars_in(app, &elevation).iter().filter(|s| s[0][1] == s[1][1] && long(s) > 0.1).map(|s| (s[0][1] * 10_000.0).round() as i32).collect();
            at.sort_unstable();
            at.dedup();
            at
        };
        let thick = |at: &[i32]| at.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>();
        let before = sides(&app);
        assert!(thick(&before).contains(&160) && thick(&before).contains(&120), "{before:?}");
        // its section is a view of its own across the beam: nothing is drawn in it, it says what
        // the bars are
        assert!(view.shapes.is_empty() && section.shapes.is_empty() && section.lines.is_empty());
        // (a little off the middle, where the size of its length stands)
        let cut = 3.0 - 0.006 * app.document.sheets()[0].views[0].scale;
        assert_eq!((section.name.as_str(), section.mark().as_str(), section.from[0], section.to[0]), ("Reinforcement drawing Beam 1 · Section A-A", "A", cut, cut));
        let said: Vec<&str> = section.notes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(said, ["(1) 2Ø12", "(3) Ø8-150", "(2) 3Ø16"]);
        let (path, own) = (section.path.clone(), view.path.clone());
        let sizes: Vec<i64> = section.dimensions.iter().map(|d| (d.length() * 1000.0).round() as i64).collect();
        assert_eq!(sizes, [300, 500]);
        // on the sheet they are two, the section right of the beam at its height; the beam's
        // elevation shows the section's mark, up over all of it, and no floor plan does
        let sheet = app.document.sheets()[0].clone();
        let [a, b, data, bars] = &sheet.views[..] else { panic!("{:?}", sheet.views) };
        // what it is and its bending schedule are views of their own, beside each other under it
        assert!(data.at[1] < a.at[1] && (data.at[1] - bars.at[1]).abs() < 1e-9 && bars.at[0] > data.at[0], "{:?}", sheet.views);
        assert_eq!(app.document.view_name(&bars.plan).as_deref(), Some("Reinforcement drawing Beam 1 · Bar schedule"));
        assert!(a.plan == own && b.plan == path && a.scale == b.scale && b.at[0] > a.at[0] && (b.at[1] - a.at[1]).abs() < 1e-9);
        let marks = crate::drawing2d::plan_sections(&app.document, &own);
        assert!(matches!(&marks[..], [(name, from, to)] if name == "A" && (from[0] - cut).abs() < 1e-9 && (to[0] - cut).abs() < 1e-9 && from[1] < 2.75 && to[1] > 3.25), "{marks:?}");
        let floor = app.document.levels()[0].path.clone();
        let floor = app.document.add_plan(&floor).unwrap();
        assert!(crate::drawing2d::plan_sections(&app.document, &floor).is_empty());
        // the cut has the five bars as circles of their own thickness, and the stirrup round them
        let rings = |app: &mut App| {
            app.cut_view(&path);
            let plane = app.document.section(&path).unwrap().plane();
            let signs = app.rebar_signs_without(plane, &Default::default());
            let long = |s: &crate::drawing::Segment| (s[0][0] - s[1][0]).hypot(s[0][1] - s[1][1]);
            assert!(signs.lines.iter().any(|s| (long(s) - 0.232).abs() < 1e-3) && signs.lines.iter().any(|s| (long(s) - 0.432).abs() < 1e-3), "the stirrup's sides");
            signs.rounds.len()
        };
        assert_eq!(rings(&mut app), 5);
        // four bars below: the section shows them with nothing done
        app.select_modelled(id);
        app.type_element_field(crate::app::kinds::modeller::element_props::ElementField::BottomBars, "4".into());
        assert_eq!(rings(&mut app), 6);
        // and thicker ones in both
        app.select_modelled(id);
        app.type_element_field(crate::app::kinds::modeller::element_props::ElementField::BottomBar, "0.025".into());
        assert!(thick(&sides(&app)).contains(&250) && !thick(&sides(&app)).contains(&160), "{:?}", sides(&app));
        app.cut_view(&elevation);
        assert!(app.cuts.get(&elevation).unwrap().below.len() >= bars_in(&app, &elevation).len());
        app.select_modelled(id);
        app.type_element_field(crate::app::kinds::modeller::element_props::ElementField::BottomBar, "0.016".into());
        // hidden in the view, or without its flag: none
        assert!(app.element_bars(&elevation, &[id.0].into(), 20.0).all().is_empty() && app.element_bars(&path, &Default::default(), 20.0).all().is_empty());
        app.select_modelled(id);
        app.type_element_field(crate::app::kinds::modeller::element_props::ElementField::BottomBars, "3".into());
        let view = app.document.section(&own).unwrap();
        assert!(view.name.starts_with("Reinforcement drawing") && view.notes.is_empty(), "{:?}", view.notes);
        let bars = table(&app, "bars");
        assert!(bars.iter().any(|r| r.starts_with("3 | stirrup | 8 | 40 | stirrup | 232 | 432 | 1468 | ")), "{bars:?}");
        let data = table(&app, "element");
        assert!(data.contains(&"Reinforcement | 2Ø12 + 3Ø16, Ø8-150".to_string()) && data.contains(&"Element | Beam 1".to_string()), "{data:?}");
        // without reinforcement: no lines of its own
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(false));
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        assert!(app.document.sections().len() == 3 && app.document.sections()[2].lines.is_empty());
    }

    /// The sections of a wall that stands askew in the plan lie square to it and along it.
    /// The bars in an elevation: as lines or as thick as they are, coloured by the view or by the
    /// rules of its template, each choice one step to undo.
    #[test]
    fn the_bars_of_an_elevation_are_lines_or_real_and_take_colours_from_the_view_and_its_template() {
        use crate::app::ViewField;
        use bim_library::annotate::Filter;
        use bim_library::template::{Look, Rule, ViewTemplate};
        let mut app = App::default();
        app.new_model("Level 0");
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let id = app.add_element("Beam", None, beam).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let path = app.document.sections()[0].path.clone();
        app.open_plan(&path);
        assert_eq!(app.properties_view().as_deref(), Some(path.as_str()));
        // both are picked in the right pane, with nothing selected
        app.selected = None;
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 1600.0));
        for wording in ["Bars as", "Colour bars by"] {
            assert!(ui.find(wording).is_ok(), "{wording}");
        }
        drop(ui);
        let bars = |app: &App| app.element_bars(&path, &Default::default(), 20.0);
        // as thick as they are, unless lines are picked: two levels of bars and 40 stirrups
        assert!(!app.bars_as_lines(&path) && bars(&app).plain.len() > 200);
        let real = bars(&app);
        let _ = app.update(Message::ViewField(ViewField::BarLook, "lines".into()));
        let lines = bars(&app).plain;
        let lying = lines.iter().filter(|s| s[0][1] == s[1][1] && long(s) > 5.9).count();
        assert_eq!((lying, lines.iter().filter(|s| s[0][0] == s[1][0] && long(s) > 0.4).count()), (2, 40));
        // the drawing itself has them
        app.cut_view(&path);
        assert!(app.cuts.get(&path).unwrap().below.iter().any(|s| s[0][1] == s[1][1] && (long(s) - 5.94).abs() < 1e-4));
        let _ = app.update(Message::Undo);
        assert_eq!(bars(&app), real);
        let _ = app.update(Message::Redo);
        assert!(app.bars_as_lines(&path));
        // by diameter: three colours, for Ø8, Ø12 and Ø16; by kind: top, bottom and stirrup
        let colours = |app: &App| { let mut c: Vec<_> = bars(app).inked.iter().map(|i| i.ink.color.unwrap()).collect(); c.sort_unstable(); c };
        let _ = app.update(Message::ViewField(ViewField::BarColours, "diameter".into()));
        let mut expected = [0.008, 0.012, 0.016].map(diameter_colour).to_vec();
        expected.sort_unstable();
        assert!(bars(&app).plain.is_empty() && colours(&app) == expected);
        app.cut_view(&path);
        assert_eq!(app.cuts.get(&path).unwrap().inked.len(), 3);
        let _ = app.update(Message::ViewField(ViewField::BarColours, "kind".into()));
        assert!(colours(&app).contains(&kind_colour(bim_core::reinforcement::BarKind::Stirrup).2));
        let _ = app.update(Message::ViewField(ViewField::BarColours, String::new()));
        assert!(bars(&app).inked.is_empty());
        // a template: Ø16 red, the stirrups left out, the rest as it is
        let rule = |key: &str, property: (&str, &str), look: Look| Rule { key: key.into(), names: bim_library::Names::new(key, key, key, key), filter: Filter { classes: vec!["IfcReinforcingBar".into()], property: Some((property.0.into(), property.1.into())), ..Filter::default() }, look };
        let mut template: ViewTemplate = bim_library::template::starter()[0].clone();
        (template.key, template.kind, template.on) = ("bars".into(), String::new(), None);
        template.rules = vec![
            rule("main", ("Diameter", "16"), Look { colour: Some([200, 0, 0]), ..Look::default() }),
            rule("stirrups", ("soort", "beugel"), Look { hidden: true, ..Look::default() }),
        ];
        app.library.view_templates.push(template);
        assert!(app.set_view_template(&path, Some("bars")));
        let shown = bars(&app);
        assert_eq!(shown.inked.iter().map(|i| (i.ink.color, i.lines.len())).collect::<Vec<_>>(), [(Some([200, 0, 0]), 1)]);
        assert_eq!(shown.plain.len(), 1, "the top bars alone: no stirrup");
        // over the view's own colours
        let _ = app.update(Message::ViewField(ViewField::BarColours, "diameter".into()));
        assert_eq!(colours(&app), { let mut c = vec![[200, 0, 0], diameter_colour(0.012)]; c.sort_unstable(); c });
    }

    /// Every choice for the bars is taken back one by one and made again, with its sheet shown.
    #[test]
    fn the_choices_for_the_bars_are_taken_back_one_by_one() {
        use crate::app::ViewField;
        let mut app = App::default();
        app.new_model("Level 0");
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let id = app.add_element("Beam", None, beam).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let path = app.document.sections()[0].path.clone();
        let _ = app.update(Message::PickOnSheet(Some(crate::app::paper::SheetPick::View(0))));
        assert_eq!(app.properties_view().as_deref(), Some(path.as_str()));
        let now = |app: &App| [ViewField::BarLook, ViewField::BarColours].map(|f| app.view_field_text(&path, f));
        let mut states = vec![now(&app)];
        for (field, value) in [(ViewField::BarColours, "diameter"), (ViewField::BarColours, "kind"), (ViewField::BarLook, "lines")] {
            let _ = app.update(Message::ViewField(field, value.into()));
            states.push(now(&app));
        }
        for then in states.iter().rev().skip(1) {
            app.undo_step();
            let base = &app.modeller.base;
            assert_eq!((app.document.drawn_is(&base.drawn), app.document.annotations_are(base.annotations.as_ref().unwrap()), base.library.as_deref() == Some(&app.library), base.standard.as_deref() == Some(&app.standard), app.document.dimensions_3d == base.dimensions_3d), (true, true, true, true, true));
            let _ = app.update(Message::Escape);
            assert_eq!(now(&app), *then);
        }
        for then in &states[1..] {
            let _ = app.update(Message::Redo);
            assert_eq!(now(&app), *then);
        }
        // a dimension that follows the model, stored a hair from where the model has it, goes back
        // to its place when a step is taken back: that is no step, and ends nothing
        let (view, k, was) = app.document.sections().iter().find_map(|s| s.dimensions.iter().position(|d| d.anchors[0].is_some()).map(|k| (s.path.clone(), k, s.dimensions[k].from))).expect("a dimension that holds on to the beam");
        app.document.dimension_mut(&view, k).unwrap().from[0] += 0.0004;
        let _ = app.update(Message::Escape);
        let _ = app.update(Message::ViewField(ViewField::BarColours, "diameter".into()));
        let _ = app.update(Message::Undo);
        let at = app.document.section(&view).unwrap().dimensions[k].from;
        assert!((at[0] - was[0]).abs() < 1e-6 && now(&app)[1] == "kind", "{at:?} {was:?}");
        let _ = app.update(Message::Redo);
        assert_eq!(now(&app)[1], "diameter");
    }

    #[test]
    fn a_turned_column_is_drawn_square_to_its_own_sides() {
        let mut app = App::default();
        app.new_model("Level 0");
        let column = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(4.0, 4.0, 0.0), end: DVec3::new(4.0, 4.0, 3.0), profile: ProfileDef::Rectangle { width: 0.5, height: 0.23 }, roll: 0.9 });
        let mut e = Element::in_project(&bim_core::TileGrid::default(), "Column", None, column);
        e.reinforcement = Some(Default::default());
        let id = app.modeller.model.add(e).unwrap();
        app.show_modelled();
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let [elevation, section] = app.document.sections() else { panic!() };
        let (elevation, section) = (elevation.path.clone(), section.path.clone());
        app.cut_view(&section);
        let points: Vec<[f32; 2]> = app.cuts.get(&section).expect("cut").fills.iter().flat_map(|f| &f.loops).flatten().copied().collect();
        let span = |points: &[[f32; 2]], k: usize| points.iter().map(|p| p[k]).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let size = |points: &[[f32; 2]], k: usize| span(points, k).1 - span(points, k).0;
        assert!((size(&points, 0) - 0.5).abs() < 1e-3 && (size(&points, 1) - 0.23).abs() < 1e-3, "{points:?}");
        // its sizes stand along the sides of what is cut
        let sizes = &app.document.section(&section).unwrap().dimensions;
        assert!(sizes.iter().any(|d| (d.length() - 0.5).abs() < 1e-6 && (d.from[1] as f32 - span(&points, 1).0).abs() < 1e-3), "{sizes:?}");
        // the elevation has its bars within its width, less the cover on both sides
        let bars: Vec<[f32; 2]> = bars_in(&app, &elevation).into_iter().flatten().collect();
        assert!(size(&bars, 0) > 0.42 && size(&bars, 0) < 0.45, "{:?}", span(&bars, 0));
    }

    #[test]
    fn a_column_is_as_long_on_its_drawing_as_its_connections_make_it() {
        use crate::app::drawings::element_drawing::{frame, standing_as_made};
        let shape = |from: f64, to: f64| Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(4.0, 4.0, from), end: DVec3::new(4.0, 4.0, to), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0 });
        let tongue = |from: f64, to: f64, half: f64| bim_core::reinforcement::Tongue { from, to, lo: -half, hi: half, cut: from };
        let made = |shape: &Shape, tongues: &[bim_core::reinforcement::Tongue]| {
            let f = standing_as_made(shape, frame(shape).unwrap(), tongues);
            [f.lo.y, f.hi.y, f.sizes[1], f.volume / 0.16].map(|v| (v * 1000.0).round() as i64)
        };
        let up = shape(1.0, 4.0);
        assert_eq!(made(&up, &[]), [1000, 4000, 3000, 3000]);
        assert_eq!(made(&up, &[tongue(3.0, 3.04, 0.2)]), [1000, 4040, 3040, 3040], "up to what it carries");
        assert_eq!(made(&up, &[tongue(2.9, 3.0, 0.0), tongue(0.0, 0.05, 0.0)]), [1050, 3900, 2850, 2850], "cut off at both ends");
        assert_eq!(made(&shape(4.0, 1.0), &[tongue(-0.04, 0.0, 0.2)]), [1000, 4040, 3040, 3040], "drawn from the top down");
    }

    #[test]
    fn the_sections_of_a_turned_panel_stand_straight() {
        let mut app = App::default();
        app.new_model("Level 0");
        let id = app.add_element("Panel", None, Shape::Planar(PlanarDef {
            form: PlanarForm::Wall { start: DVec2::new(1.0, 2.0), end: DVec2::new(1.0 + 7.176 * 0.8, 2.0 + 7.176 * 0.6), base: 0.0, height: 3.28 },
            thickness: 0.2,
            openings: (0..4).map(|k| Opening { along: 0.345 + 1.793 * f64::from(k), sill: 0.955, width: 1.107, height: 1.259, framing: None }).collect(),
            build_up: None,
        })).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        app.select_modelled(id);
        let _ = app.update(Message::Cages(true));
        app.select_modelled(id);
        app.element_drawing(Language::English);
        let sections: Vec<String> = app.document.sections()[1..].iter().map(|s| s.path.clone()).collect();
        assert_eq!(sections.len(), 2);
        // the cut of the upright one is as wide as the wall is thick and that of the level one as
        // deep, each with its concrete in line with the drawing's own axes
        for (path, axis, long) in [(&sections[0], 0, (0.0, 3.28)), (&sections[1], 1, (0.0, 7.176))] {
            app.cut_view(path);
            let cut = app.cuts.get(path).cloned().expect("cut");
            let points: Vec<[f32; 2]> = cut.fills.iter().flat_map(|f| &f.loops).flatten().copied().collect();
            let span = |k: usize| points.iter().map(|p| f64::from(p[k])).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
            let (thin, run) = (span(axis), span(1 - axis));
            assert!((thin.1 - thin.0 - 0.2).abs() < 1e-3, "{path}: {thin:?}");
            assert!((run.0 - long.0).abs() < 1e-3 && (run.1 - long.1).abs() < 1e-3, "{path}: {run:?}");
        }
    }

    #[test]
    fn a_reinforced_column_has_its_bars_upright_and_its_stirrups_across() {
        let column = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(4.0, 4.0, 0.0), end: DVec3::new(4.0, 4.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let mut e = Element::in_project(&bim_core::TileGrid::default(), "Column", None, column.clone());
        e.reinforcement = Some(Default::default());
        let f = frame(&column).unwrap();
        let b = bar_drawing(&e, &column, &f, 20.0, 1, &[]).unwrap();
        // its section lies level halfway up it, beside the elevation
        let [slice] = &b.slices[..] else { panic!() };
        assert!(slice.level == Some(1.5) && !slice.over && (slice.hi - slice.lo - DVec2::new(0.3, 0.5)).length() < 1e-9, "{slice:?}");
        // its elevation shows the bars of the model: a stirrup every 150 over 2.94, both sides
        assert!(b.every && b.lines.is_empty() && b.shapes.is_empty());
        let mut app = App::default();
        app.new_model("Level 0");
        let id = app.modeller.model.add(e.clone()).unwrap();
        app.show_modelled();
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let path = app.document.sections()[0].path.clone();
        let lines = bars_in(&app, &path);
        assert_eq!(lines.iter().filter(|s| s[0][1] == s[1][1] && (long(s) - 0.232).abs() < 0.01).count(), 2 * 20);
        let (lo, hi) = lines.iter().flatten().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])));
        assert!((lo - 0.03).abs() < 1e-4 && (hi - 2.97).abs() < 1e-4, "{lo} {hi}");
        // a sloping member has no section of its own, nor one without reinforcement
        let rafter = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::ZERO, end: DVec3::new(4.0, 0.0, 2.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        assert!(bar_drawing(&e, &rafter, &frame(&rafter).unwrap(), 20.0, 1, &[]).is_none());
        e.reinforcement = None;
        assert!(bar_drawing(&e, &column, &f, 20.0, 1, &[]).is_none());
    }

    #[test]
    fn the_drawing_of_a_wall_is_an_elevation_with_dimensions_and_a_text_block_on_a_sheet() {
        let mut app = App::default();
        app.new_model("Level 0");
        let id = app.add_element("Wall", None, wall()).unwrap();
        let other = app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(1.0, 2.0), end: DVec2::new(1.0, 6.0), base: 0.0, height: 3.0 }, thickness: 0.14, openings: Vec::new(), build_up: None })).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let [view] = app.document.sections() else { panic!() };
        // the other wall is hidden in it, the wall itself not
        let key = |id: bim_core::ElementId| crate::units::UnitKey::Element(crate::model::ElementKey { model: 0, source: id.0 });
        assert!(view.hidden.contains(&key(other)) && !view.hidden.contains(&key(id)));
        // the dimension lines lie outside it: under its foot and left of its start
        assert!(view.dimensions.iter().all(|d| d.from[1] <= 1e-9 || d.from[0] <= 1e-9), "{:?}", view.dimensions);
        assert_eq!((view.name.as_str(), view.kind, view.scale), ("Element drawing Wall 1", SectionKind::Elevation, 20.0));
        // three along its foot through the opening and its length; three up and its height
        let lengths: Vec<i64> = view.dimensions.iter().flat_map(|d| d.intervals()).map(|(_, [a,b])| ((b[0]-a[0]).hypot(b[1]-a[1]) * 1000.).round() as i64).collect();
        assert_eq!(lengths, [2800, 1200, 2000, 6000, 900, 1500, 600, 3000]);
        let text: Vec<&str> = view.notes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(text, ["Wall 1", "6000 × 3000 × 140 mm", "Volume: 2.268 m³"]);
        assert!(view.crop.is_some());
        let [sheet] = app.document.sheets() else { panic!() };
        assert_eq!((sheet.name.as_str(), sheet.views.len(), sheet.views[0].scale), ("Element drawing Wall 1", 1, 20.0));
        // a second one of the same element gets a name of its own
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        assert_eq!(app.document.sections()[1].name, "Element drawing Wall 1 (2)");
    }

    #[test]
    fn a_drawing_of_an_older_version_is_made_again_in_views_of_its_own_on_its_sheet() {
        let mut app = App::default();
        app.new_model("Level 0");
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let id = app.add_element("Beam", None, beam).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        // as an older version left it: one view with everything in it, known by its name alone
        let old = app.document.add_section_of(SectionKind::Elevation, "Reinforcement drawing Beam 1 (2)", [0.0, -0.2], [6.0, -0.2], 0.4).unwrap();
        app.document.add_note(&old, [0.0, 2.0], "(1) 2Ø12");
        let sheet = app.document.add_sheet("Reinforcement drawing Beam 1 (2)");
        app.document.place_plan(&sheet, &old).unwrap();
        // and another view someone put beside it
        let other = app.document.add_section("Own section", [0.0, 5.0], [6.0, 5.0], 1.0).unwrap();
        app.document.place_plan(&sheet, &other).unwrap();
        let number = app.document.sheet(&sheet).unwrap().number.clone();
        // (as a file opened with it)
        app.settle_modelled();
        assert_eq!(app.drawn_element(&sheet), Some((id, true)));
        // the button of the element makes that drawing again: no second sheet
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let views = |app: &App| app.document.sheet(&sheet).unwrap().views.iter().map(|v| app.document.view_name(&v.plan).unwrap().to_string()).collect::<Vec<_>>();
        let name = "Reinforcement drawing Beam 1";
        let made = ["Own section".to_string(), name.to_string(), format!("{name} · Section A-A"), format!("{name} · Element data"), format!("{name} · Bar schedule")];
        assert_eq!(views(&app), made);
        assert!(app.document.sheets().len() == 1 && app.document.section(&old).is_none());
        let now = app.document.sheet(&sheet).unwrap();
        assert_eq!((now.number.as_str(), now.name.as_str()), (number.as_str(), name));
        assert_eq!(app.drawn_element(&sheet), Some((id, false)));
        // one step back: the old view stands there again
        let _ = app.update(Message::Undo);
        assert_eq!(views(&app), ["Reinforcement drawing Beam 1 (2)", "Own section"]);
        let _ = app.update(Message::Redo);
        assert_eq!(views(&app), made);
        // made again from its sheet: as many views as before
        let _ = app.update(Message::RemakeDrawing(std::sync::Arc::from(sheet.as_str()), Language::English));
        assert_eq!(views(&app), made);
        assert_eq!((app.document.sections().len(), app.document.sheets().len()), (3, 1));
    }

    #[test]
    fn a_panel_gets_cages_round_its_windows_its_equals_the_same_and_a_drawing_with_sections() {
        let mut app = App::default();
        app.new_model("Level 0");
        let panel = |y: f64, length: f64| Shape::Planar(PlanarDef {
            form: PlanarForm::Wall { start: DVec2::new(0.0, y), end: DVec2::new(length, y), base: 0.0, height: 3.28 },
            thickness: 0.2,
            openings: (0..4).map(|k| bim_core::Opening { along: 0.345 + 1.793 * f64::from(k), sill: 0.955, width: 1.107, height: 1.259, framing: None }).collect(),
            build_up: None,
        });
        let ids: Vec<_> = [(0.0, 7.176), (5.0, 7.176), (10.0, 7.176), (15.0, 7.4)].map(|(y, length)| app.add_element("Panel", None, panel(y, length)).unwrap()).to_vec();
        let nets = |app: &App, k: usize| app.modeller.model.get(ids[k]).unwrap().nets;
        app.select_modelled(ids[0]);
        let _ = app.update(Message::Reinforce(true));
        app.select_modelled(ids[0]);
        let _ = app.update(Message::Cages(true));
        assert!(app.modeller.refusal.is_none() && nets(&app, 0).unwrap().cages.is_some());
        // a size typed in millimetres
        app.select_modelled(ids[0]);
        app.type_element_field(crate::app::kinds::modeller::element_props::ElementField::Cage(bim_core::reinforcement::CageSize::LowerSpacing), "100".into());
        assert!((nets(&app, 0).unwrap().cages.unwrap().lower.spacing - 0.1).abs() < 1e-9);
        // the two equal to it take it over in one step; the longer one does not
        app.select_modelled(ids[0]);
        let _ = app.update(Message::ReinforceEqual);
        assert!(nets(&app, 1) == nets(&app, 0) && nets(&app, 2) == nets(&app, 0) && nets(&app, 3).is_none());
        let _ = app.update(Message::Undo);
        assert!(nets(&app, 1).is_none() && nets(&app, 2).is_none() && nets(&app, 0).is_some());
        let _ = app.update(Message::Redo);
        assert!(nets(&app, 2).is_some());
        // its drawing: the bars, the section through a window and the one through the piers
        app.select_modelled(ids[0]);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let [view, across, level] = app.document.sections() else { panic!("{:?}", app.document.sections().iter().map(|s| &s.name).collect::<Vec<_>>()) };
        let text: Vec<&str> = [view, across, level].into_iter().flat_map(|v| &v.notes).map(|n| n.text.as_str()).collect();
        for part in [") 4Ø20", ") 2Ø16", ") 2Ø8", ") 4Ø12", ") Ø8-100", ") Ø8-200", ") Ø6-200"] {
            assert!(text.iter().any(|t| t.ends_with(part)), "{part}: {text:?}");
        }
        // nothing is drawn in any of them: they show the panel and its bars
        assert!([view, across, level].iter().all(|s| s.shapes.is_empty() && s.lines.is_empty()));
        assert!([across, level].iter().all(|s| s.kind == SectionKind::Section));
        // every stirrup under the windows, not one of each kind: 0.887 high, both sides
        let legs = bars_in(&app, &view.path).iter().filter(|s| s[0][0] == s[1][0] && (long(s) - 0.887).abs() < 0.02).count();
        assert!(legs > 2 * 60, "{legs}");
        assert!((level.level().unwrap() - (0.955 + 1.259 / 2.0)).abs() < 1e-9 && across.level().is_none());
        // beside each other and over each other in line: three views to pick one by one
        let sheet = app.document.sheets()[0].clone();
        let [a, b, c, _, _] = &sheet.views[..] else { panic!("{:?}", sheet.views) };
        assert!((b.at[1] - a.at[1]).abs() < 1e-9 && b.at[0] > a.at[0] + 7.176 / 20.0 && (c.at[0] - a.at[0]).abs() < 1e-9 && c.at[1] > a.at[1] + 3.28 / 20.0);
        let marks: Vec<String> = crate::drawing2d::plan_sections(&app.document, &view.path).into_iter().map(|(m, ..)| m).collect();
        assert_eq!(marks, ["A", "B"]);
        let (path, across, level) = (view.path.clone(), across.path.clone(), level.path.clone());
        // the bars cut: circles; the stirrups: lines with a side of the cage's depth
        let signs = |app: &App, path: &str| {
            let signs = app.rebar_signs_without(app.document.section(path).unwrap().plane(), &Default::default());
            let width = signs.lines.iter().flatten().map(|p| p[1]).chain(signs.rounds.iter().flat_map(|r| [r.at[1] - r.radius, r.at[1] + r.radius])).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
            (signs.rounds.len(), signs.lines.len(), width)
        };
        // 26 bars lie along it over and under the window: 8Ø20, 4Ø16 and 14Ø8
        let (rings, sides, _) = signs(&app, &across);
        assert!(rings == 26 && sides >= 8, "{rings} {sides}");
        let (rings, sides, _) = signs(&app, &level);
        assert!(rings >= 20 && sides >= 20, "{rings} {sides}");
        let concrete = |app: &mut App, path: &str, axis: usize| {
            app.cut_view(path);
            let cut = app.cuts.get(path).cloned().expect("cut");
            let at = cut.fills.iter().flat_map(|f| &f.loops).flatten().map(|p| p[axis]);
            let (lo, hi) = at.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
            (cut.fills.len(), hi - lo)
        };
        for (view, axis, pieces) in [(&across, 0, 2), (&level, 1, 5)] {
            let (many, thick) = concrete(&mut app, view, axis);
            assert!(many >= 1 && (thick - 0.2).abs() < 1e-4, "{view}: {many} {thick}, {pieces} pieces");
        }
        // a thicker wall: the cuts and the size in the section with it, the views stay in line
        let mut thicker = app.modeller.model.get(ids[0]).unwrap().clone();
        if let Shape::Planar(p) = &mut thicker.shape {
            p.thickness = 0.25;
        }
        app.modeller.model.replace(thicker).unwrap();
        app.show_modelled();
        for (view, axis) in [(&across, 0), (&level, 1)] {
            let (_, thick) = concrete(&mut app, view, axis);
            assert!((thick - 0.25).abs() < 1e-4, "{thick}");
        }
        let size = app.document.section(&across).unwrap().dimensions[0].length();
        assert!((size - 0.25).abs() < 1e-6, "{size}");
        assert_eq!(app.document.sheets()[0].views.iter().map(|v| v.at).collect::<Vec<_>>(), sheet.views.iter().map(|v| v.at).collect::<Vec<_>>());
        let view = app.document.section(&path).unwrap();
        // at 1:20, on the paper that takes, and no grid lines through the bars
        let crop = view.crop.unwrap();
        assert_eq!((view.scale, app.document.view_presentation(&path)["grids"].as_bool()), (20.0, Some(false)));
        let sheet = app.document.sheets().iter().find(|s| s.name.starts_with("Reinforcement drawing")).unwrap();
        assert!(sheet.views[0].scale == 20.0 && (0..2).all(|i| (crop.1[i] - crop.0[i]) / 20.0 < sheet.paper[i]), "{crop:?} on {:?}", sheet.paper);
        // a window standing in a wall is measured as an opening of its own is
        let window = Shape::Point(bim_core::PointDef { at: glam::DVec3::new(2.0, 20.0, 0.9), rotation: 0.0, size: glam::DVec3::new(1.0, 0.04, 1.2), opening: Some(bim_core::OpeningKind::Window), mirrored: false, role: Default::default() });
        let mut open = panel(20.0, 7.4);
        if let Shape::Planar(p) = &mut open {
            p.openings.clear();
        }
        let bare = app.add_element("Bare", None, open).unwrap();
        app.add_element("Window", None, window).unwrap();
        app.select_modelled(bare);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let view = app.document.sections().iter().find(|v| v.name.contains("Bare")).expect("the drawing");
        assert!(view.dimensions.iter().any(|d| d.references().any(|(p, _)| (p[0] - 1.5).abs() < 1e-6)), "{:?}", view.dimensions);
        // nets again
        app.select_modelled(ids[0]);
        let _ = app.update(Message::Cages(false));
        assert!(nets(&app, 0).unwrap().cages.is_none());
    }

    #[test]
    fn a_slab_with_nets_gets_a_reinforcement_drawing_and_rows_in_the_schedule() {
        let mut app = App::default();
        app.new_model("Level 0");
        let p = DVec2::new;
        let slab = PlanarForm::Slab { outline: vec![p(0.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
        let level = app.work_plane().2;
        let id = app.add_element("Slab", level, Shape::Planar(PlanarDef { form: slab, thickness: 0.25, openings: Vec::new(), build_up: None })).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        assert!(app.modeller.refusal.is_none() && app.modeller.model.get(id).unwrap().nets.is_some());
        // the schedule: the bottom net's bars both ways, then the top net's
        let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").expect("the bar schedule");
        let cells: Vec<Vec<String>> = listed.rows.iter().map(|r| r.cells[1..9].iter().map(|c| c.clone().unwrap_or_default()).collect()).collect();
        assert_eq!(cells, [
            ["1", "bottom net", "10", "27", "straight", "", "", "5940"],
            ["2", "bottom net", "10", "40", "straight", "", "", "3940"],
            ["3", "top net", "8", "27", "straight", "", "", "5940"],
            ["4", "top net", "8", "40", "straight", "", "", "3940"],
        ]);
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let view = app.document.plans().iter().find(|v| v.name.starts_with("Reinforcement drawing")).expect("the drawing");
        let text: Vec<&str> = view.notes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(text, ["(1) Ø10-150 bottom net", "(2) Ø10-150 bottom net", "(3) Ø8-150 top net", "(4) Ø8-150 top net"]);
        let (data, bars) = (table(&app, "element"), table(&app, "bars"));
        assert!(data.contains(&"Reinforcement | bottom Ø10-150 #, top Ø8-150 #".to_string()) && bars.iter().any(|r| r.starts_with("2 | bottom net | 10 | 40 | straight | 3940 | ")), "{data:?} {bars:?}");
        // a dot per row; the bottom bars whole lines, as long as the slab less its cover
        assert!(view.shapes.is_empty() && view.lines.is_empty());
        let path = view.path.clone();
        let dots = |app: &App| bars_in(app, &path).iter().filter(|s| long(s) < 0.03).count() / 12;
        assert_eq!(dots(&app), 4);
        assert_eq!(bars_in(&app, &path).iter().filter(|s| (long(s) - 5.94).abs() < 1e-3).count(), 1, "the top bar along it is dashed");
        // a top diameter of 0 takes the top net away
        app.select_modelled(id);
        app.type_element_field(crate::app::kinds::modeller::element_props::ElementField::TopBar, "0".into());
        assert!(app.modeller.model.get(id).unwrap().nets.unwrap().top.is_none());
        assert_eq!(dots(&app), 2, "and out of its drawing");
        assert_eq!(app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap().rows.len(), 2);
    }

    #[test]
    fn a_stepped_beam_shows_a_stirrup_per_block_and_lists_its_marks_as_the_schedule_does() {
        let ring = bim_library::ProfileShape::Ledge { h: 1.03, b: 0.5, web: 0.25, left: 0.1, left_seat: 0.413, right_seat: 0.68, nib: 0.07, nib_h: 0.15 };
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::ZERO, end: DVec3::new(7.17, 0.0, 0.0), profile: ProfileDef::Catalogue { designation: "ring".into(), shape: ring }, roll: 0.0 });
        let mut e = Element::in_project(&bim_core::TileGrid::default(), "Beam", None, beam.clone());
        e.reinforcement = Some(Default::default());
        e.extras = vec![bim_core::reinforcement::Extra::Stirrups { from: 0.03, to: 1.2, diameter: 0.008, spacing: 0.1, sort: None }];
        let d = bar_drawing(&e, &beam, &frame(&beam).unwrap(), 20.0, 1, &[]).unwrap();
        let [slice] = &d.slices[..] else { panic!() };
        // its steps along its foot and up its side
        assert!(d.shapes.is_empty() && d.fine && slice.chains.len() == 2 && slice.chains[0].len() == 5, "{slice:?}");
        // top, bottom, corners, then four rows of stirrups and four in the stretch
        let notes: Vec<&str> = slice.notes.iter().map(|(_, t)| t.as_str()).collect();
        assert!(notes[0].starts_with("(1) ") && notes[1] == "(4-7) Ø8-150" && notes[2].starts_with("(2) ") && notes[3].starts_with("(3) ") && notes[3].ends_with("Ø12") && notes[4] == "(8-11) Ø8-100 x = 30-1200", "{notes:?}");
    }

    #[test]
    fn the_section_of_a_shortened_beam_stands_clear_of_the_size_of_its_length() {
        use bim_core::reinforcement::Tongue;
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::ZERO, end: DVec3::new(7.2, 0.0, 0.0), profile: ProfileDef::Rectangle { width: 0.5, height: 0.54 }, roll: 0.0 });
        let mut e = Element::in_project(&bim_core::TileGrid::default(), "Beam", None, beam.clone());
        e.reinforcement = Some(Default::default());
        let frame = frame(&beam).unwrap();
        // 300 is cut off its start, nothing off its end: its size stands at 3750
        let cut = [Tongue { from: 0.0, to: 0.3, lo: 0.0, hi: 0.0, cut: 0.3 }];
        for (tongues, middle) in [(&cut[..], 3.75), (&[][..], 3.6)] {
            let d = bar_drawing(&e, &beam, &frame, 20.0, 1, tongues).unwrap();
            assert!((d.slices[0].from[0] - (middle - 0.12)).abs() < 1e-9, "{middle}: {:?}", d.slices[0].from);
        }
    }

    #[test]
    fn a_pile_cap_is_drawn_with_the_marks_of_its_basket() {
        use bim_core::reinforcement::{Bars, Reinforcement};
        let mut app = App::default();
        app.new_model("Level 0");
        let grid = app.modeller.model.grid;
        let shape = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, -1.2), end: DVec3::ZERO, profile: ProfileDef::Rectangle { width: 3.1, height: 2.2 }, roll: 0.0 });
        let mut e = Element::in_project(&grid, "Cap", None, shape);
        e.reinforcement = Some(Reinforcement { cover: 0.05, top: Bars { count: 5, diameter: 0.012 }, bottom: Bars { count: 13, diameter: 0.025 }, side: Bars { count: 14, diameter: 0.016 }, stirrup: 0.01, spacing: 0.2, basket: true, ..Default::default() });
        let id = app.modeller.model.add(e).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        // the marks stand in its sections, beside the bars
        let notes: Vec<&str> = app.document.sections().iter().flat_map(|v| &v.notes).map(|n| n.text.as_str()).collect();
        for mark in ["(1) 5Ø12", "(2) 13Ø25", "(3) 14Ø16", "(4) Ø10-200", "(5) 5Ø12"] {
            assert!(notes.contains(&mark), "{mark}: {notes:?}");
        }
    }

    /// Three edge beams halved onto each other with dowels of `dowel` metres (0: none), and the
    /// drawing made of the middle one.
    fn halved_beams(dowel: f64) -> App {
        use bim_library::joint::Param;
        let ring = bim_library::ProfileShape::Ledge { h: 1.03, b: 0.5, web: 0.25, left: 0.1, left_seat: 0.413, right_seat: 0.68, nib: 0.07, nib_h: 0.15 };
        let mut app = App::default();
        app.new_model("Level 0");
        let grid = app.modeller.model.grid;
        let ids: Vec<_> = (0..3).map(|k| {
            let from = f64::from(k) * 7.2;
            let shape = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(from, 0.0, 0.0), end: DVec3::new(from + 7.2, 0.0, 0.0), profile: ProfileDef::Catalogue { designation: "ring".into(), shape: ring.clone() }, roll: 0.0 });
            let mut e = Element::in_project(&grid, "Ring beam", None, shape);
            e.reinforcement = Some(Default::default());
            app.modeller.model.add(e).unwrap()
        }).collect();
        let seat = bim_library::joint::entry("precast.lap.beams").unwrap().joint.with(Param::Length, 0.2).with(Param::Height, 0.413).with(Param::Bolt, dowel);
        for pair in ids.windows(2) {
            app.modeller.model.connect_with(pair, &seat, "Seat").unwrap();
        }
        app.select_modelled(ids[1]);
        let _ = app.update(Message::ElementDrawing(Language::English));
        app
    }

    /// The sizes of a dimension line, in millimetres.
    fn millimetres(d: &crate::document::Dimension) -> Vec<i64> {
        d.intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round() as i64).collect()
    }

    #[test]
    fn a_beam_seen_from_above_has_the_dowels_of_its_halved_ends_dimensioned() {
        let app = halved_beams(0.016);
        let top = app.document.sections().iter().find(|v| v.name.ends_with("Top view")).expect("its view from above");
        let sizes: Vec<Vec<i64>> = top.dimensions.iter().map(millimetres).collect();
        // along it a dowel's place in each end, across it the two of an end 120 apart
        assert!(sizes.iter().any(|s| s.len() == 3 && (s.iter().sum::<i64>() - 7400).abs() <= 1), "{sizes:?}");
        assert!(sizes.iter().any(|s| s.len() == 3 && (s.iter().sum::<i64>() - 570).abs() <= 1 && (s[1] - 120).abs() <= 1), "{sizes:?}");
    }

    #[test]
    fn a_beam_halved_at_its_ends_has_its_cuts_dimensioned_and_its_bars_within_them() {
        let app = halved_beams(0.0);
        let mm = millimetres;
        let view = app.document.sections().iter().find(|v| v.name.starts_with("Reinforcement drawing")).expect("the drawing");
        let sizes: Vec<Vec<i64>> = view.dimensions.iter().map(mm).collect();
        // along its foot the tongues and what is between them, then all of it; up both ends the cut
        assert!(sizes.iter().any(|s| s.len() == 3 && (s[0] - 220).abs() <= 1 && (s[2] - 220).abs() <= 1), "{sizes:?}");
        assert!(sizes.iter().any(|s| s.len() == 1 && s[0] == 7400), "{sizes:?}");
        assert!(sizes.iter().filter(|s| s.len() == 2 && s.iter().sum::<i64>() == 1030 && s.iter().any(|v| (v - 413).abs() <= 10)).count() == 2, "{sizes:?}");
        // the section's steps: 70, 100, 250 and 150 along its foot
        let section = app.document.sections().iter().find(|v| v.name.ends_with("Section A-A")).expect("its section");
        let sizes: Vec<Vec<i64>> = section.dimensions.iter().map(mm).collect();
        assert!(sizes.iter().any(|s| s.len() == 4 && s.iter().sum::<i64>() == 570), "{sizes:?}");
        // no bar reaches out of the beam
        let (from, to) = view.dimensions.iter().filter(|d| d.references().count() == 2 && d.length() > 7.0).map(|d| (d.to[0], d.from[0])).next().unwrap();
        let shown = bars_in(&app, &view.path).into_iter().flatten().map(|p| f64::from(p[0])).collect::<Vec<_>>();
        assert!(!shown.is_empty() && shown.iter().all(|x| *x > from + 0.02 && *x < to - 0.02), "{from} {to}");
        // seen from above, over the elevation: as long as it is with its ends, and its steps up its
        // side; the elevation has no letter for it
        let top = app.document.sections().iter().find(|v| v.name.ends_with("Top view")).expect("its view from above");
        let sizes: Vec<Vec<i64>> = top.dimensions.iter().map(mm).collect();
        assert!(sizes.iter().any(|s| *s == [7400]), "{sizes:?}");
        assert!(sizes.iter().any(|s| s.len() == 4 && s.iter().sum::<i64>() == 570), "{sizes:?}");
        assert_eq!(view.presentation["section_marks"].as_array().map(Vec::len), Some(1));
        let sheet = app.document.sheets().last().unwrap();
        let at = |path: &str| sheet.views.iter().find(|v| v.plan == path).map(|v| v.at).unwrap();
        assert!(at(&top.path)[1] > at(&view.path)[1] && (at(&top.path)[0] - at(&view.path)[0]).abs() < 1e-9, "{:?} {:?}", at(&top.path), at(&view.path));
    }

    #[test]
    fn a_wall_between_two_others_shows_its_ducts_and_its_starter_bars() {
        let mut app = App::default();
        app.new_model("Level 0");
        let level = app.work_plane().2;
        let wall = |base: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(1.0, 2.0), end: DVec2::new(7.0, 2.0), base, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let ids: Vec<_> = (0..3).map(|k| app.add_element("Wall", level.clone(), wall(3.02 * k as f64)).unwrap()).collect();
        let ducts = bim_library::joint::entry("precast.ducts.wall").unwrap().joint;
        for pair in [[ids[0], ids[1]], [ids[1], ids[2]]] {
            app.modeller.model.connect_with(&pair, &ducts, "Ducts").unwrap();
        }
        let shape = app.modeller.model.get(ids[1]).unwrap().shape.clone();
        let f = frame(&shape).unwrap();
        let c = coupling(&app.modeller.model, ids[1], &f);
        // 6 m at 800, at least 120 from the ends: eight of each, the same distance from both ends
        assert_eq!((c.ducts.len(), c.starters.len()), (8, 8));
        assert!((c.ducts[0] - 0.2).abs() < 1e-3 && (c.ducts[7] - 5.8).abs() < 1e-3 && (c.duct, c.high) == (0.06, 0.65), "{c:?}");
        assert!((c.out - 0.67).abs() < 2e-3 && (c.length - 1.22).abs() < 2e-3, "{c:?}");
        // the lowest has starter bars only, the highest ducts only
        let of = |k: usize| { let s = app.modeller.model.get(ids[k]).unwrap().shape.clone(); coupling(&app.modeller.model, ids[k], &frame(&s).unwrap()) };
        assert_eq!((of(0).ducts.len(), of(0).starters.len(), of(2).ducts.len(), of(2).starters.len()), (0, 8, 8, 0));
        app.select_modelled(ids[1]);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let view = app.document.sections().iter().find(|v| v.name.starts_with("Element drawing")).expect("the drawing");
        let text: Vec<&str> = view.notes.iter().map(|n| n.text.as_str()).collect();
        assert!(text.contains(&"8 ducts Ø60, 650 high") && text.contains(&"8 starter bars Ø20 L = 1220, 670 standing out"), "{text:?}");
        // the starter bars 20 thick, 550 in the wall and broken off over it; the ducts dashed
        assert!(view.lines.is_empty());
        let lines = bars_in(&app, &view.path);
        assert_eq!(lines.iter().filter(|s| s[0][0] == s[1][0] && long(s) > 0.6).count(), 2 * 8);
        assert_eq!(lines.iter().filter(|s| s[0][1] == s[1][1] && (long(s) - 0.02).abs() < 1e-4).count(), 2 * 8);
        // a chain through the ducts under it and one through the starter bars over it
        let chains: Vec<f64> = view.dimensions.iter().filter(|d| d.references().count() == 10).map(|d| d.from[1]).collect();
        assert!(chains.len() == 2 && (chains[0] - 3.02).abs() < 1e-9 && chains[1] > 6.02, "{:?}", view.dimensions);
    }

    #[test]
    fn a_wall_with_nets_has_its_bars_drawn_in_its_elevation_round_its_opening() {
        let wall = wall();
        let mut e = Element::in_project(&bim_core::TileGrid::default(), "Wall", None, wall.clone());
        e.nets = Some(Default::default());
        let f = frame(&wall).unwrap();
        let Shape::Planar(def) = &wall else { panic!() };
        let d = net_drawing(&e, &wall, &f, 50.0, &def.openings, 5, ["left net", "right net", "", "", "", ""], None).unwrap();
        assert!(d.notes.iter().any(|(_, t)| t == "(5) Ø10-150 left net") && d.notes.iter().any(|(_, t)| t.ends_with("right net")), "{:?}", d.notes);
        // all of it stays in the wall: 6 long, 3 high
        assert!(d.lines.iter().flatten().all(|q| q[0] > -0.1 && q[0] < 6.1 && q[1] > -0.1 && q[1] < 3.1));
        // beside the window the bars are short: more rows than the four of a wall without one
        assert!(d.notes.len() > 4, "{}", d.notes.len());
        e.nets = None;
        assert!(net_drawing(&e, &wall, &f, 50.0, &def.openings, 5, [""; 6], None).is_none());
    }

    #[test]
    fn the_reinforcement_tool_reinforces_what_is_clicked_and_esc_lets_it_go() {
        let mut app = App::default();
        app.new_model("Level 0");
        let level = app.work_plane().2;
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let id = app.add_element("Beam", level, beam).unwrap();
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = glam::Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let _ = app.update(Message::RebarTool(crate::app::rebar::RebarTool::Usual));
        assert!(app.modeller.rebar_tool.is_some() && !app.selecting());
        let (x, y) = app.on_screen(DVec3::new(3.0, 0.0, 3.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        assert!(app.modeller.model.get(id).unwrap().reinforcement.is_some(), "the beam clicked is reinforced");
        assert!(app.modeller.rebar_tool.is_some(), "the tool stays on");
        // a second click leaves it as it is
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        assert_eq!(app.modeller.model.get(id).unwrap().reinforcement, Some(Default::default()));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.rebar_tool.is_none() && app.selecting());
    }
}
