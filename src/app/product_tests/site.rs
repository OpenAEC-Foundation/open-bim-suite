#![allow(dead_code)]
//! Tests of the site crate that drive `update` or the views, so they run here.

pub mod geo {
    #![allow(dead_code)]
    use suite_site::geo::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use crate::model::{Layer};
    use bim_civil::ground::{Boring, Sounding};
    use bim_gis::{Rd};


    use crate::app::SideTab;

    use bim_civil::ground::Row;

    use bim_gis::pdok::Place;

    fn words() -> Words {
        Words { model: "Soundings".into(), columns: "Soundings".into(), graphs: "Cone resistance".into() }
    }

    /// A test of 2 m: soft to 1 m (1 MPa), then firm (20 MPa).
    fn sounding(name: &str, place: Option<[f64; 2]>, ground: Option<f64>) -> Sounding {
        let rows = (1..=8).map(|i| Row { depth: i as f64 * 0.25, cone: if i <= 4 { 1.0 } else { 20.0 }, friction: None, ratio: None }).collect();
        Sounding { name: name.into(), place, ground, date: Some("2020-03-09".into()), rows }
    }

    fn extent(layer: &Layer) -> ([f32; 3], [f32; 3]) {
        layer.positions.chunks_exact(3).fold(([f32::MAX; 3], [f32::MIN; 3]), |(low, high), p| (std::array::from_fn(|k| low[k].min(p[k])), std::array::from_fn(|k| high[k].max(p[k]))))
    }

    fn boring(name: &str, place: Option<[f64; 2]>, ground: Option<f64>, clay_from: f64) -> Boring {
        use bim_civil::ground::Stratum;
        Boring { name: name.into(), place, ground, date: None, layers: vec![Stratum { top: 0.0, bottom: clay_from, name: "zand".into() }, Stratum { top: clay_from, bottom: 5.0, name: "siltigeKlei".into() }] }
    }

    #[test]
    fn the_geotechnics_tab_offers_the_soundings() {
        let mut app = App::default();
        app.side_tab = SideTab::Geo;
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Open GEF files").is_ok());
        assert!(ui.find("Load soundings around the place").is_ok());
        drop(ui);
        app.gis.place = Some(Place { name: "Test".into(), kind: "adres".into(), rd: Rd::new(155_000.0, 463_000.0) });
        assert!(app.gis_center().is_some());
    }
}

pub mod gis {
    #![allow(dead_code)]
    use suite_site::gis::*;
    use crate::app::{App, Message as AppMessage};
    use crate::model::Model;
    use bim_gis::pdok::{self, Layer, Place};
    use bim_gis::{Frame, Rd};
    use glam::DVec3;
    use std::sync::Arc;

    /// The model of a layer's features, as the GeoJSON reader makes it.
    fn model_of(name: String, layer: Layer, items: &[serde_json::Value], frame: &Frame, more: bool) -> Result<Fetched, String> {
        model_on(name, layer, items, frame, more, None)
    }


    use crate::app::SideTab;

    use serde_json::json;

    fn place() -> Place {
        Place { name: "Stadhuisplein 1, 3811LM Amersfoort".into(), kind: "adres".into(), rd: Rd::new(154_792.05, 463_172.16) }
    }

    /// A building of the register: a triangle with a corner at `corner`.
    fn building(corner: [f64; 2]) -> serde_json::Value {
        let [x, y] = corner;
        json!({"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[x, y],[x + 10.0, y],[x, y + 8.0],[x, y]]]},"properties":{"identificatie":"0307100000370278","bouwjaar":1974}})
    }

    /// A parcel of the cadastral map: a square with a corner at `corner`.
    fn parcel(corner: [f64; 2]) -> serde_json::Value {
        let [x, y] = corner;
        json!({"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[x, y],[x + 20.0, y],[x + 20.0, y + 20.0],[x, y + 20.0],[x, y]]]},
            "properties":{"akr_kadastrale_gemeente_code_waarde":"AMF00","sectie":"E","perceelnummer":7948}})
    }

    /// The lowest corner of what the scene draws of the model at `index`.
    fn low_corner(app: &App, index: usize) -> [f32; 3] {
        let scene = app.model.as_ref().unwrap();
        let entry = &app.models[index];
        let mut low = [f32::INFINITY; 3];
        for layer in scene.layers.iter().skip(entry.layers.start).take(entry.layers.len()) {
            for p in layer.positions.chunks_exact(3) {
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                }
            }
        }
        low
    }

    #[test]
    fn typed_coordinates_choose_a_place_without_a_search() {
        let mut app = App::default();
        let _ = app.update(AppMessage::Gis(Message::Query("155000 463000".into())));
        let _ = app.update(AppMessage::Gis(Message::Search));
        assert_eq!(app.gis.place.as_ref().map(|p| p.rd), Some(Rd::new(155_000.0, 463_000.0)));
        assert!(!app.gis.searching);
        assert_eq!(app.gis_center(), Some(Rd::new(155_000.0, 463_000.0)));
        // an address is searched: the tab waits for the places
        let _ = app.update(AppMessage::Gis(Message::Query("Stadhuisplein 1 Amersfoort".into())));
        let _ = app.update(AppMessage::Gis(Message::Search));
        assert!(app.gis.searching);
    }

    #[test]
    fn the_best_place_found_is_chosen_and_another_can_be_picked() {
        let mut app = App::default();
        let other = Place { name: "Stadhuisplein, Amersfoort".into(), kind: "weg".into(), rd: Rd::new(154_841.405, 463_136.52) };
        let _ = app.update(AppMessage::Gis(Message::Found(Ok(vec![other.clone(), place()]))));
        assert_eq!(app.gis.place, Some(other));
        let _ = app.update(AppMessage::Gis(Message::Pick(1)));
        assert_eq!(app.gis.place, Some(place()));
        // a number typed: the address, not the street the search puts first
        let street = Place { name: "Stadhuisplein, Amersfoort".into(), kind: "weg".into(), rd: Rd::new(154_841.405, 463_136.52) };
        let found = [street.clone(), place()];
        assert_eq!(best("Stadhuisplein 1 Amersfoort", &found), Some(&place()));
        assert_eq!(best("Stadhuisplein Amersfoort", &found), Some(&street));
        assert_eq!(best("Stadhuisplein 1", &[street.clone()]), Some(&street));
        assert_eq!(best("3811LM", &[]), None);
        // a search that fails says why and keeps the place
        let _ = app.update(AppMessage::Gis(Message::Found(Err("PDOK: no connection".into()))));
        assert_eq!((app.gis.place.clone(), app.gis.note.clone()), (Some(place()), Some(Note::Failed("PDOK: no connection".into()))));
    }

    #[test]
    fn fetched_layers_become_models_around_the_place_at_the_zero_of_the_project() {
        let mut app = App::default();
        app.gis.place = Some(place());
        let center = app.gis_center().unwrap();
        let (frame, _) = app.gis_frame(center);
        assert_eq!(frame, Frame::at(center));
        // a parcel 30 m east and 40 m north of the place, a building 5 m west and 2 m south
        let parcels = model_of("Percelen.geojson".into(), Layer::Parcels, &[parcel([center.x + 30.0, center.y + 40.0])], &frame, false).unwrap();
        let buildings = model_of("Panden.geojson".into(), Layer::Buildings, &[building([center.x - 5.0, center.y - 2.0])], &frame, true).unwrap();
        let empty = model_of("Leeg.geojson".into(), Layer::Buildings, &[], &frame, false).unwrap();
        assert!(empty.model.is_none());
        let _ = app.update(AppMessage::Gis(Message::Fetched(Ok((frame, vec![parcels, buildings])))));
        assert_eq!(app.models.len(), 2);
        assert_eq!(app.side_tab, SideTab::Gis);
        // map layers have no zero point of their own to mark in the view
        assert!(app.zero_points().is_empty());
        assert_eq!(app.gis.note, Some(Note::Loaded(vec![(Layer::Parcels, 1), (Layer::Buildings, 1)], true)));
        // each lies where the grid puts it, whatever its reader took off
        let low = low_corner(&app, 0);
        assert!((low[0] - 30.0).abs() < 0.2 && (low[1] - 40.0).abs() < 0.2, "{low:?}");
        let low = low_corner(&app, 1);
        assert!((low[0] + 5.0).abs() < 1e-3 && (low[1] + 2.0).abs() < 1e-3, "{low:?}");
        // the register's words are the element's properties
        let scene = app.model.as_ref().unwrap();
        assert!(scene.props.values().any(|props| props.contains("0307100000370278") && props.contains("1974")), "{:?}", scene.props.values().next());
        assert!(scene.props.values().any(|props| props.contains("AMF00 E 7948")));
        // a second fetch, around another place, lands in the same frame
        app.gis.place = Some(Place { name: "Elders".into(), kind: "adres".into(), rd: Rd::new(center.x + 400.0, center.y) });
        let again = app.gis_center().unwrap();
        let (frame_again, _) = app.gis_frame(again);
        assert_eq!(frame_again, frame);
        let more = model_of("Panden elders.geojson".into(), Layer::Buildings, &[building([again.x, again.y])], &frame_again, false).unwrap();
        let _ = app.update(AppMessage::Gis(Message::Fetched(Ok((frame_again, vec![more])))));
        let far = low_corner(&app, 2);
        assert!((far[0] - 400.0).abs() < 1e-3 && far[1].abs() < 1e-3, "{far:?}");
        assert!((low_corner(&app, 1)[0] + 5.0).abs() < 1e-3);
    }

    #[test]
    fn a_georeferenced_model_takes_the_surroundings_at_their_true_place_turned_as_it_is() {
        // a model whose zero lies at a grid point, its x axis pointing north, drawn 100 m off
        // its own zero (the anchor its reader took off)
        let layer = crate::model::Layer { name: "Walls".into(), positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0], indices: vec![0, 1, 2], elements: vec![(10, 0, 3)], ..Default::default() };
        let mut model = Model::new(std::path::PathBuf::from("x.ifc"), "IFC", vec![layer]);
        model.project.info.extend([
            ("Georeference coordinate system".to_string(), "EPSG:28992".to_string()),
            ("Georeference eastings, northings (m)".to_string(), "154800.000, 463200.000".to_string()),
            ("Georeference rotation (degrees)".to_string(), "90".to_string()),
        ]);
        model.origins = vec![crate::model::Origin { anchor: Some(DVec3::new(100.0, 0.0, 0.0)), shift: DVec3::ZERO }];
        let mut app = App::default();
        app.set_model(Arc::new(model));
        // no place is chosen: the model says where it lies
        assert_eq!(app.gis_center(), Some(Rd::new(154_800.0, 463_200.0)));
        let (frame, to_scene) = app.gis_frame(Rd::new(154_800.0, 463_200.0));
        assert_eq!((frame, to_scene), (Frame { origin: Rd::new(154_800.0, 463_200.0), rotation: 90.0 }, DVec3::new(-100.0, 0.0, 0.0)));
        // a building 10 m east of the model's zero: at y = -10 in the model, 100 m back in the scene
        let fetched = model_of("Panden.geojson".into(), Layer::Buildings, &[building([154_810.0, 463_200.0])], &frame, false).unwrap();
        let _ = app.update(AppMessage::Gis(Message::Fetched(Ok((frame, vec![fetched])))));
        assert_eq!(app.models.len(), 2);
        let low = low_corner(&app, 1);
        // its corners: (0, -10), (0, -20) and (8, -10) in the model
        assert!((low[0] + 100.0).abs() < 1e-3 && (low[1] + 20.0).abs() < 1e-3, "{low:?}");
    }

    #[test]
    fn the_gis_tab_searches_and_offers_the_surroundings() {
        let mut app = App::default();
        let _ = app.update(AppMessage::SideTab(SideTab::Gis));
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("Search a place first, or open a model with a georeference.").is_ok());
            assert!(ui.find("Parcels").is_ok() && ui.find("Buildings (3D)").is_ok() && ui.find("250 m").is_ok());
            // nothing to fetch around yet
            let _ = ui.click("Load surroundings");
            assert!(ui.into_messages().next().is_none());
        }
        let _ = app.update(AppMessage::Gis(Message::Found(Ok(vec![place()]))));
        let _ = app.update(AppMessage::Gis(Message::Layer(Layer::Parcels, false)));
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        let shown = coordinates(place().rd);
        assert!(shown.starts_with("RD 154792.05, 463172.16 · 52.1567") && ui.find(shown.as_str()).is_ok(), "{shown}");
        ui.click("500 m").expect("the radius");
        ui.click("Load surroundings").expect("the place is chosen");
        let messages: Vec<AppMessage> = ui.into_messages().collect();
        assert!(matches!(messages[..], [AppMessage::Gis(Message::Radius(500)), AppMessage::Gis(Message::Fetch(_))]), "{messages:?}");
    }

    #[test]
    fn a_section_of_the_gis_tab_folds_and_opens() {
        let mut app = App::default();
        let _ = app.update(AppMessage::SideTab(SideTab::Gis));
        // where the maps come from is folded until it is asked for
        let sources = "Parcels and buildings come from the Dutch land registry through PDOK (the Netherlands only). The request tells PDOK which place you are looking at; nothing else goes along.";
        let press = |app: &mut App, title: &str| {
            let mut ui = crate::app::test_ui(app, iced::Size::new(1400.0, 1200.0));
            ui.click(title).unwrap_or_else(|_| panic!("{title}"));
            let messages: Vec<AppMessage> = ui.into_messages().collect();
            assert!(matches!(messages[..], [AppMessage::Gis(Message::Fold(_))]), "{messages:?}");
            for message in messages {
                let _ = app.update(message);
            }
        };
        let shows = |app: &App, words: &str| crate::app::test_ui(app, iced::Size::new(1400.0, 1200.0)).find(words).is_ok();
        assert!(!shows(&app, sources) && shows(&app, "Load surroundings"));
        press(&mut app, "SOURCES AND PRIVACY");
        press(&mut app, "SURROUNDINGS");
        assert!(shows(&app, sources) && !shows(&app, "Load surroundings") && shows(&app, "Load terrain"));
        press(&mut app, "SURROUNDINGS");
        assert!(shows(&app, "Load surroundings"));
    }

    #[test]
    #[ignore = "asks the live services of PDOK"]
    fn the_live_services_give_a_place_and_its_surroundings() {
        let places = get(&pdok::search_url("Stadhuisplein 1 Amersfoort", 5)).and_then(|answer| pdok::parse_search(&answer)).unwrap();
        let place = places.iter().find(|p| p.kind == "adres").expect("an address");
        assert!(place.rd.distance(Rd::new(154_792.0, 463_172.0)) < 50.0, "{place:?}");
        let names = vec![(Layer::Parcels, "Percelen.geojson".to_string()), (Layer::Buildings, "Panden.geojson".to_string())];
        let fetched = fetch(names, pdok::Bounds::around(place.rd, 100.0), Frame::at(place.rd), None).unwrap();
        assert_eq!(fetched.len(), 2);
        for part in &fetched {
            assert!(part.count > 3 && part.model.is_some() && !part.more, "{:?}: {}", part.layer, part.count);
        }
        // a town centre within 500 m holds more buildings than one page: the pages are followed
        let many = fetch(vec![(Layer::Buildings, "Panden.geojson".to_string())], pdok::Bounds::around(place.rd, 500.0), Frame::at(place.rd), None).unwrap();
        assert!(many[0].count > pdok::PAGE, "{}", many[0].count);
    }

    #[test]
    #[ignore = "asks the live services of PDOK and of the 3D register of buildings"]
    fn the_live_services_give_the_topography_and_buildings_that_stand_up() {
        let center = Rd::new(154_792.0, 463_172.0);
        let names: Vec<(Layer, String)> = Layer::ALL.into_iter().filter(|l| l.topography()).map(|l| (l, format!("{}.geojson", l.key()))).collect();
        let fetched = fetch(names, pdok::Bounds::around(center, 100.0), Frame::at(center), None).unwrap();
        assert_eq!(fetched.len(), 5);
        // a town centre has roads, and each layer that has something is a model
        let roads = fetched.iter().find(|part| part.layer == Layer::Roads).unwrap();
        assert!(roads.count > 3 && roads.model.is_some(), "{}", roads.count);
        for part in &fetched {
            assert_eq!(part.model.is_some(), part.count > 0, "{:?}", part.layer);
        }
        // the buildings stand up: the model reaches well above the ground
        let buildings = fetch(vec![(Layer::Buildings, "Panden.geojson".to_string())], pdok::Bounds::around(center, 100.0), Frame::at(center), None).unwrap();
        let top = buildings[0].model.as_ref().unwrap().layers.iter().flat_map(|layer| layer.positions.chunks_exact(3).map(|p| p[2])).fold(f32::NEG_INFINITY, f32::max);
        assert!(top > 5.0, "the highest point of the buildings: {top}");
    }

    #[test]
    fn the_surroundings_lie_on_the_terrain_when_there_is_one() {
        let frame = Frame::at(Rd::new(154_800.0, 463_200.0));
        // ground 3 m over the zero level, everywhere within 50 m of the zero
        let tin = bim_civil::Tin::from_parts(vec![[-50.0, -50.0, 3.0], [50.0, -50.0, 3.0], [50.0, 50.0, 3.0], [-50.0, 50.0, 3.0]], vec![[0, 1, 2], [0, 2, 3]]);
        let lowest = |fetched: Fetched| fetched.model.unwrap().layers[0].positions.chunks_exact(3).map(|p| p[2]).fold(f32::INFINITY, f32::min);
        let on = model_on("Panden.geojson".into(), Layer::Buildings, &[building([154_810.0, 463_200.0])], &frame, false, Some(&tin)).unwrap();
        assert!((lowest(on) - 3.05).abs() < 1e-3);
        let lines = model_on("Percelen.geojson".into(), Layer::Parcels, &[parcel([154_810.0, 463_200.0])], &frame, false, Some(&tin)).unwrap();
        assert!((lowest(lines) - 3.06).abs() < 1e-2);
        // without terrain they lie at the zero level
        let flat = model_on("Panden.geojson".into(), Layer::Buildings, &[building([154_810.0, 463_200.0])], &frame, false, None).unwrap();
        assert_eq!(lowest(flat), 0.0);
    }
}

pub mod terrain {
    #![allow(dead_code)]
    use suite_site::terrain::*;
    use crate::app::ext::*;
    use crate::app::{App, Message as AppMessage};
    use bim_gis::{Frame, Rd};


    use crate::app::SideTab;

    use bim_gis::heights::Grid;

    use bim_gis::pdok::Place;

    fn words() -> Words {
        Words { model: "Terrain".into(), ground: "Terrain".into(), contours: "Contours".into() }
    }

    /// A grid of 11 by 11 heights every 10 m around a place: one metre up every ten to the east,
    /// from 2 m above NAP at the west edge, and a gap (a building) in the middle.
    fn grid(center: Rd) -> Grid {
        let mut heights: Vec<f32> = (0..11).flat_map(|_| (0..11).map(|c| 2.0 + c as f32)).collect();
        heights[5 * 11 + 5] = f32::NAN;
        Grid { west: center.x - 55.0, north: center.y + 55.0, cell: [10.0, 10.0], cols: 11, rows: 11, heights }
    }

    /// The lowest and highest place of what the scene draws of the model at `index`.
    fn extent(app: &App, index: usize) -> ([f32; 3], [f32; 3]) {
        let scene = app.model.as_ref().unwrap();
        let mut ends = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for layer in scene.layers.iter().skip(app.models[index].layers.start).take(app.models[index].layers.len()) {
            for p in layer.positions.chunks_exact(3) {
                for k in 0..3 {
                    ends.0[k] = ends.0[k].min(p[k]);
                    ends.1[k] = ends.1[k].max(p[k]);
                }
            }
        }
        ends
    }

    #[test]
    fn a_grid_of_heights_becomes_ground_with_contours_around_the_zero_of_the_project() {
        let center = Rd::new(154_800.0, 463_200.0);
        let done = of_grid(&grid(center), &Frame::at(center), None, 1.0, &words()).unwrap();
        // the ground at the place is the zero level: 7 m above NAP there (the gap is filled)
        assert!((done.level - 7.0).abs() < 1e-6 || (done.level - 6.0).abs() < 1e-6, "{}", done.level);
        assert_eq!((done.facts.points, done.facts.triangles), (121, 200));
        assert_eq!((done.facts.low, done.facts.high), (2.0, 12.0));
        // every whole metre of the source between its ends: 2 up to 11
        assert_eq!(done.facts.contours, 10);
        let mut app = App::default();
        app.gis.place = Some(Place { name: "Hier".into(), kind: "adres".into(), rd: center });
        let _ = app.update(AppMessage::Gis(crate::app::gis::Message::Terrain(Message::Done(Some(Ok(done.clone()))))));
        assert_eq!((app.models.len(), app.side_tab), (1, SideTab::Gis));
        assert_eq!(app.gis.terrain.note, Some(Note::Loaded(done.facts)));
        // 100 by 100 m around the place, from 5 m below to 5 m above the zero level (and the contours a little over it)
        let (low, high) = extent(&app, 0);
        assert!((low[0] + 50.0).abs() < 1e-3 && (high[0] - 50.0).abs() < 1e-3 && (low[1] + 50.0).abs() < 1e-3, "{low:?} {high:?}");
        assert!((f64::from(low[2]) - (2.0 - done.level)).abs() < 1e-3 && (f64::from(high[2]) - (12.0 - done.level)).abs() < 0.05, "{low:?} {high:?}");
        // the properties say the heights of the source; a contour says its own
        let scene = app.model.as_ref().unwrap();
        assert!(scene.props.values().any(|props| props.contains("\"Lowest (m)\":2.0") && props.contains("\"Highest (m)\":12.0")), "{:?}", scene.props.values().next());
        assert!(scene.props.values().any(|props| props.contains("\"Height (m)\":5.0")));
        // the surface is kept: measured against a level of the source, 7 m above NAP
        let _ = app.update(AppMessage::Gis(crate::app::gis::Message::Terrain(Message::Level("7,0".into()))));
        let _ = app.update(AppMessage::Gis(crate::app::gis::Message::Terrain(Message::Measure)));
        let (level, volume) = app.gis.terrain.measured.expect("measured");
        // 100 by 100 m rising from 2 to 12 m: a wedge of 12 500 m³ each way about the middle
        assert!(level == 7.0 && (volume.above - 12_500.0).abs() < 1.0 && (volume.below - 12_500.0).abs() < 1.0, "{volume:?}");
        assert!(app.kept_terrain().is_some_and(|kept| kept.mapped && kept.tin.height(20.0, 0.0).is_some_and(|z| (z - 2.0).abs() < 1e-6)));
        // words that are no number measure nothing
        let _ = app.update(AppMessage::Gis(crate::app::gis::Message::Terrain(Message::Level("hoog".into()))));
        let _ = app.update(AppMessage::Gis(crate::app::gis::Message::Terrain(Message::Measure)));
        assert!(app.gis.terrain.measured.is_none());
        // it is a map layer: no zero point of its own, and the next fetch keeps this zero and level
        assert!(app.zero_points().is_empty());
        assert_eq!(app.gis_level(), Some(done.level));
        assert_eq!(app.gis_frame(Rd::new(center.x + 300.0, center.y)).0, Frame::at(center));
    }

    #[test]
    fn terrain_loaded_again_comes_in_place_of_the_last_and_takes_its_rain_away() {
        let center = Rd::new(154_800.0, 463_200.0);
        let mut app = App::default();
        app.gis.place = Some(Place { name: "Hier".into(), kind: "adres".into(), rd: center });
        let send = |app: &mut App, message: Message| { let _ = app.update(AppMessage::Gis(crate::app::gis::Message::Terrain(message))); };
        let made = |interval: f64| of_grid(&grid(center), &Frame::at(center), None, interval, &words()).unwrap();
        let first = made(1.0);
        send(&mut app, Message::Done(Some(Ok(first.clone()))));
        let names = crate::app::site::terrain::RainWords { model: "Rainwater".into(), streams: "Water course".into(), pools: "Pool".into() };
        let (model, rain) = crate::app::site::terrain::rain_model(&first.tin, first.level, &names);
        send(&mut app, Message::Rained(first.model.id, std::sync::Arc::new(model), rain));
        assert_eq!(app.models.len(), 2);
        // the same place with contours every 5 m: one surface, the new one, and no rain of the old
        let second = made(5.0);
        send(&mut app, Message::Done(Some(Ok(second.clone()))));
        assert_eq!(app.models.iter().map(|entry| entry.model.id).collect::<Vec<_>>(), [second.model.id]);
        assert!(app.gis.terrain.rain.is_none() && app.is_map_layer(&second.model));
        assert_eq!(app.kept_terrain().map(|kept| kept.model), Some(second.model.id));
        // a surface with another name stands beside it
        let mut other = words();
        other.model = "Design".into();
        send(&mut app, Message::Done(Some(Ok(of_grid(&grid(center), &Frame::at(center), None, 1.0, &other).unwrap()))));
        assert_eq!(app.models.len(), 2);
    }

    #[test]
    fn rain_over_the_terrain_runs_to_its_foot_and_is_worked_out_again_in_place_of_the_last() {
        let center = Rd::new(154_800.0, 463_200.0);
        // the ground rises to the east, with a pit of a metre in it
        let mut heights = grid(center);
        heights.heights[5 * 11 + 5] = 6.0;
        heights.heights[3 * 11 + 7] = 7.0;
        let done = of_grid(&heights, &Frame::at(center), None, 1.0, &words()).unwrap();
        let mut app = App::default();
        app.gis.place = Some(Place { name: "Hier".into(), kind: "adres".into(), rd: center });
        let send = |app: &mut App, message: Message| { let _ = app.update(AppMessage::Gis(crate::app::gis::Message::Terrain(message))); };
        // no terrain: nothing to work out
        send(&mut app, Message::Rain(openaec_ui::Language::English));
        assert!(!app.gis.terrain.working);
        send(&mut app, Message::Done(Some(Ok(done.clone()))));
        let names = crate::app::site::terrain::RainWords { model: "Rainwater".into(), streams: "Water course".into(), pools: "Pool".into() };
        let (model, rain) = crate::app::site::terrain::rain_model(&done.tin, done.level, &names);
        assert!(rain.streams > 0 && rain.pools == 1 && rain.volume > 0.0, "{rain:?}");
        let ground = app.models[0].model.id;
        let model = std::sync::Arc::new(model);
        send(&mut app, Message::Rained(ground, model.clone(), rain));
        assert_eq!(app.models.len(), 2);
        let scene = app.model.as_ref().unwrap();
        // it runs over a metre deep pit at 9 m, whose lowest rim lies at 8 m
        assert!(scene.props.values().any(|p| p.contains("\"Depth (m)\":1.0") && p.contains("\"Water level (m)\":8.0")), "{:?}", scene.props.values().filter(|p| p.contains("Pool")).collect::<Vec<_>>());
        // it lies on the ground
        let ((low, high), (g_low, g_high)) = (extent(&app, 1), extent(&app, 0));
        assert!((0..3).all(|k| low[k] >= g_low[k] - 0.1 && high[k] <= g_high[k] + 0.1), "{low:?} {high:?}");
        assert!(app.zero_points().is_empty());
        // once more: in place of the last
        let (again, rain) = crate::app::site::terrain::rain_model(&done.tin, done.level, &names);
        send(&mut app, Message::Rained(ground, std::sync::Arc::new(again), rain));
        assert_eq!(app.models.len(), 2);
        assert!(app.models.iter().all(|m| m.model.id != model.id));
        // for a surface no longer there it adds nothing
        send(&mut app, Message::Rained(u64::MAX, model, rain));
        assert_eq!(app.models.len(), 2);
    }

    #[test]
    fn the_gis_tab_offers_the_terrain() {
        let mut app = App::default();
        let _ = app.update(AppMessage::SideTab(SideTab::Gis));
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("Load terrain").is_ok() && ui.find("Surface from a points file…").is_ok());
            // no place yet: nothing to fetch around
            let _ = ui.click("Load terrain");
            assert!(ui.into_messages().next().is_none());
        }
        app.gis.place = Some(Place { name: "Hier".into(), kind: "adres".into(), rd: Rd::new(154_800.0, 463_200.0) });
        // the terrain stands below the place, the map and the surroundings, and still in a window 800 high
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 800.0));
        for words in ["Load terrain", "Surface from a points file…"] {
            let seen = ui.find(words).unwrap().visible_bounds().unwrap_or_else(|| panic!("{words} lies out of sight"));
            assert!(seen.y + seen.height <= 800.0 && seen.height > 10.0, "{words}: {seen:?}");
        }
        ui.click("1 m").expect("the interval");
        ui.click("Load terrain").expect("the place is chosen");
        let messages: Vec<AppMessage> = ui.into_messages().collect();
        use crate::app::gis::Message as Gis;
        assert!(matches!(messages[..], [AppMessage::Gis(Gis::Terrain(Message::Interval(i))), AppMessage::Gis(Gis::Terrain(Message::Fetch(_)))] if i == 1.0), "{messages:?}");
        let _ = app.update(AppMessage::Gis(Gis::Terrain(Message::Interval(1.0))));
        assert_eq!(app.gis.terrain.interval, 1.0);
    }
}

pub mod geo_hooked {
    #![allow(dead_code)]
    use suite_site::geo::*;
    use crate::app::{App};
    use crate::model::{Layer};
    use bim_civil::ground::{Boring, Sounding};
    use bim_gis::{Rd};
    use openaec_ui::Language;


    use crate::app::SideTab;

    use bim_civil::ground::Row;

    fn words() -> Words {
        Words { model: "Soundings".into(), columns: "Soundings".into(), graphs: "Cone resistance".into() }
    }

    /// A test of 2 m: soft to 1 m (1 MPa), then firm (20 MPa).
    fn sounding(name: &str, place: Option<[f64; 2]>, ground: Option<f64>) -> Sounding {
        let rows = (1..=8).map(|i| Row { depth: i as f64 * 0.25, cone: if i <= 4 { 1.0 } else { 20.0 }, friction: None, ratio: None }).collect();
        Sounding { name: name.into(), place, ground, date: Some("2020-03-09".into()), rows }
    }

    fn extent(layer: &Layer) -> ([f32; 3], [f32; 3]) {
        layer.positions.chunks_exact(3).fold(([f32::MAX; 3], [f32::MIN; 3]), |(low, high), p| (std::array::from_fn(|k| low[k].min(p[k])), std::array::from_fn(|k| high[k].max(p[k]))))
    }

    fn boring(name: &str, place: Option<[f64; 2]>, ground: Option<f64>, clay_from: f64) -> Boring {
        use bim_civil::ground::Stratum;
        Boring { name: name.into(), place, ground, date: None, layers: vec![Stratum { top: 0.0, bottom: clay_from, name: "zand".into() }, Stratum { top: clay_from, bottom: 5.0, name: "siltigeKlei".into() }] }
    }

    #[test]
    fn soundings_read_become_a_model_and_set_the_zero_of_an_empty_project() {
        let mut app = App::default();
        let read = Read { soundings: vec![sounding("S01", Some([155_010.0, 463_020.0]), Some(4.0))], source: "GEF".into(), more: false, failed: vec!["x.gef: not a GEF file".into()] };
        let _ = app.update_geo(Message::Done(Language::English, Some(Ok(read))));
        assert_eq!(app.side_tab, SideTab::Geo);
        assert_eq!(app.models.len().max(1), 1);
        // no place was chosen: the zero of the project lies at the test, its ground at the zero level
        assert_eq!(app.gis.zero, Some(Rd::new(155_010.0, 463_020.0)));
        assert_eq!(app.gis.zero_level, Some(4.0));
        assert_eq!(app.gis.geo.note, Some(Note::Loaded { count: 1, unplaced: 0, more: false, failed: vec!["x.gef: not a GEF file".into()] }));
        // nothing found says so; files that are no soundings say why
        let _ = app.update_geo(Message::Done(Language::English, Some(Ok(Read { soundings: Vec::new(), source: String::new(), more: false, failed: Vec::new() }))));
        assert_eq!(app.gis.geo.note, Some(Note::Nothing));
        let _ = app.update_geo(Message::Done(Language::English, Some(Ok(Read { soundings: Vec::new(), source: String::new(), more: false, failed: vec!["a".into(), "b".into()] }))));
        assert_eq!(app.gis.geo.note, Some(Note::Failed("a; b".into())));
    }

    #[test]
    fn borings_read_are_kept_and_modelled_on_request() {
        let mut app = App::default();
        let read = Bored { borings: vec![boring("W", Some([154_980.0, 463_000.0]), Some(2.0), 2.0), boring("E", Some([155_020.0, 463_000.0]), Some(2.5), 3.0)], source: "GEF".into(), more: false, failed: Vec::new() };
        let _ = app.update_geo(Message::Bored(Language::English, Some(Ok(read))));
        assert_eq!(app.gis.geo.borings.len(), 2);
        assert_eq!(app.gis.geo.borings_note, Some(Note::Loaded { count: 2, unplaced: 0, more: false, failed: Vec::new() }));
        // the zero of the project lies at the first boring, its ground at the zero level
        assert_eq!((app.gis.zero, app.gis.zero_level), (Some(Rd::new(154_980.0, 463_000.0)), Some(2.0)));
        let _ = app.update_geo(Message::Model(Language::English));
        assert_eq!(app.gis.geo.modelled, Some(4));
        assert_eq!(app.models.len(), 2);
        assert!(app.models.iter().all(|entry| app.is_map_layer(&entry.model)));
        assert_eq!(app.side_tab, SideTab::Geo);
        // made again: in place of the last
        let _ = app.update_geo(Message::Model(Language::English));
        assert_eq!(app.models.len(), 2);
    }

    #[test]
    fn what_the_register_gives_again_comes_in_place_of_the_last_and_files_stay_beside_each_other() {
        let mut app = App::default();
        let borings = |source: &str, names: &[&str]| Bored { borings: names.iter().map(|name| boring(name, Some([154_980.0, 463_000.0]), Some(2.0), 2.0)).collect(), source: source.into(), more: false, failed: Vec::new() };
        let register = bim_gis::bro::BORINGS_SOURCE;
        let _ = app.update_geo(Message::Bored(Language::English, Some(Ok(borings(register, &["A", "B"])))));
        let _ = app.update_geo(Message::Bored(Language::English, Some(Ok(borings(register, &["A", "B", "C"])))));
        assert_eq!((app.models.len(), app.gis.geo.borings.len()), (1, 3));
        let soundings = || Read { soundings: vec![sounding("S01", Some([155_010.0, 463_020.0]), Some(4.0))], source: bim_gis::bro::SOURCE.into(), more: false, failed: Vec::new() };
        for _ in 0..2 {
            let _ = app.update_geo(Message::Done(Language::English, Some(Ok(soundings()))));
        }
        assert_eq!(app.models.len(), 2);
        // files opened one after another are each there
        let _ = app.update_geo(Message::Bored(Language::English, Some(Ok(borings("GEF", &["D"])))));
        let _ = app.update_geo(Message::Bored(Language::English, Some(Ok(borings("GEF", &["E"])))));
        assert_eq!((app.models.len(), app.gis.geo.borings.len()), (4, 5));
    }
}

pub mod map {
    #![allow(dead_code)]
    use suite_site::map::*;
    use crate::app::{App};
    use bim_gis::map::{Picture};
    use bim_gis::pdok::Bounds;
    use bim_gis::{Frame, Rd};
    use std::sync::Arc;


    use crate::app::SideTab;

    use bim_gis::pdok::Place;

    fn words() -> Words {
        Words { model: "Map".into(), layer: "Background map".into(), source: "test".into() }
    }

    /// A picture of 200 m around a place: its west half red, its east half blue.
    fn halves(center: Rd) -> (Picture, Bounds) {
        let bounds = Bounds::around(center, 100.0);
        let pixels = (0..4).flat_map(|_| [[255, 0, 0], [255, 0, 0], [0, 0, 255], [0, 0, 255]]).collect();
        (Picture::new(bounds, 4, 4, pixels).unwrap(), bounds)
    }

    #[test]
    fn a_map_made_is_a_map_layer_at_the_zero_of_the_project() {
        let center = Rd::new(155_000.0, 463_000.0);
        let (picture, bounds) = halves(center);
        let frame = Frame::at(center);
        let mut app = App::default();
        app.gis.place = Some(Place { name: "Test".into(), kind: "adres".into(), rd: center });
        let model = Arc::new(map_model(&picture, &frame, bounds, None, &words()));
        let _ = app.update_map(Message::Done(Ok(Done { model: model.clone(), frame, pixel: 50.0 })));
        assert_eq!(app.side_tab, SideTab::Gis);
        assert!(app.is_map_layer(&model));
        assert_eq!(app.gis.zero, Some(center));
        assert_eq!(app.gis.map.note, Some(Note::Loaded(50.0)));
        // a service that fails says so and adds nothing
        let _ = app.update_map(Message::Done(Err("no network".into())));
        assert_eq!(app.gis.map.note, Some(Note::Failed("no network".into())));
    }
}
