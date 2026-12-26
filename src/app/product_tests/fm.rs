#![allow(dead_code)]
use suite_fm::*;
use crate::app::{App};
use crate::model::Model;
use crate::selection::Pickable;

pub mod tests {
    use super::*;

    #[test]
    fn a_pump_is_an_asset_takes_a_sensor_its_readings_colour_it_and_the_project_file_keeps_them() {
        use crate::model::Layer;
        let layer = |name: &str, x: f32, id: u64| Layer {
            name: name.into(),
            positions: vec![x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x, 1.0, 0.0],
            indices: vec![0, 1, 2],
            elements: vec![(id, 0, 3)],
            ..Layer::default()
        };
        let mut model = Model::new("plant.ifc".into(), "IFC", vec![layer("Pumps", 0.0, 1), layer("Walls", 3.0, 2)]);
        model.props.insert(1, serde_json::json!({"GlobalId": "pump-1", "IfcType": "IfcPump", "Name": "CV-pomp"}).to_string());
        model.props.insert(2, serde_json::json!({"GlobalId": "wall-1", "IfcType": "IfcWall", "Name": "Wand"}).to_string());
        let mut app = App::default();
        app.set_model(std::sync::Arc::new(model));
        // the pump is an asset, the wall is not; its group picks it
        let assets = app.fm_assets();
        assert_eq!(assets, vec![("IfcPump".to_string(), vec![1])]);
        let _ = app.fm_update(Event::PickGroup("IfcPump".into()));
        assert_eq!(app.sel.items(), [Pickable::Element(1)]);
        // a sensor on it, and a reading
        let _ = app.fm_update(Event::Name("T-aanvoer".into()));
        let _ = app.fm_update(Event::AddSensor);
        let sensor = app.fm.register.sensors[0].clone();
        assert_eq!((sensor.name.as_str(), sensor.kind, sensor.element.as_str()), ("T-aanvoer", SensorKind::Temperature, "pump-1"));
        let _ = app.fm_update(Event::Value("27,5".into()));
        let _ = app.fm_update(Event::AddReading(0));
        assert_eq!(app.fm.register.sensors[0].readings.last().map(|r| r.value), Some(27.5));
        // shown: the pump in the colour of 27.5 °C, near the top of 16 to 28 (red), the wall see-through
        let _ = app.fm_update(Event::Show(Some(SensorKind::Temperature)));
        let model = app.model.clone().unwrap();
        let looks = app.fm_looks(3, |u| match u {
            1 => Some(crate::explode::UnitOwner::Element(1)),
            2 => Some(crate::explode::UnitOwner::Element(2)),
            _ => None,
        }).unwrap();
        let unpack = |v: f32| { let n = v as u32 - 1; [(n >> 16) as u8, (n >> 8) as u8, n as u8] };
        let [r, g, b] = unpack(looks[1][0]);
        assert!(r > 200 && b == 0 && g < 60, "{r} {g} {b}");
        assert!(looks[2][2] > 0.5, "the wall see-through");
        // readings of a file: to the sensor of their name, and a new one for a name not known
        let (found, _) = read_csv("sensor,time,value\nT-aanvoer,2026-11-28T10:00,26\nCO2-ruimte,2026-11-28T10:00,900\n").unwrap();
        assert_eq!(app.fm_take_readings(found), (2, 2));
        assert_eq!(app.fm.register.sensors.len(), 2);
        assert_eq!(app.fm.register.sensors[0].readings.len(), 2);
        // the project file keeps them
        let project = app.project_now(std::path::Path::new("."));
        assert_eq!(project.fm, app.fm.register);
        let back = crate::app::project_file::Project::read(&project.write()).expect("read back");
        assert_eq!(back.fm, app.fm.register);
        let _ = model;
    }

    /// A plant with two pumps.
    fn pumps() -> App {
        use crate::model::Layer;
        let layer = Layer {
            name: "Pumps".into(),
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 3.0, 0.0, 0.0, 4.0, 0.0, 0.0, 3.0, 1.0, 0.0],
            indices: vec![0, 1, 2, 3, 4, 5],
            elements: vec![(1, 0, 3), (2, 3, 3)],
            ..Layer::default()
        };
        let mut model = Model::new("plant.ifc".into(), "IFC", vec![layer]);
        for id in [1u64, 2] {
            model.props.insert(id, serde_json::json!({"GlobalId": format!("pump-{id}"), "IfcType": "IfcPump", "Name": format!("Pump {id}")}).to_string());
        }
        let mut app = App::default();
        app.set_model(std::sync::Arc::new(model));
        app
    }

    #[test]
    fn every_change_of_the_sensors_is_one_step_to_take_back_and_to_make_again() {
        use crate::app::Message;
        let mut app = pumps();
        let folder = std::env::temp_dir().join(format!("suite-fm-undo-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("readings.csv");
        std::fs::write(&file, "sensor;tijd;waarde\nT1;2026-11-28 08:00;19,5\nT9;2026-11-28 08:00;21\n").unwrap();
        // what is only typed or picked is no step
        for event in [Event::Name("T1".into()), Event::PickGroup("IfcPump".into())] {
            let _ = app.update(Message::Fm(event));
        }
        assert!(!app.modeller.history.can_undo() && !app.unsaved());
        app.sel.clear();
        app.sel.extend([Pickable::Element(1)]);
        let mut states = vec![app.fm.register.clone()];
        let mut step = |app: &mut App, what: &str, events: Vec<Event>| {
            for event in events {
                let _ = app.update(Message::Fm(event));
            }
            assert_ne!(states.last(), Some(&app.fm.register), "{what} changes the sensors");
            states.push(app.fm.register.clone());
        };
        step(&mut app, "add", vec![Event::AddSensor]);
        step(&mut app, "reading", vec![Event::Value("20,5".into()), Event::AddReading(0)]);
        app.sel.clear();
        app.sel.extend([Pickable::Element(2)]);
        step(&mut app, "hang", vec![Event::Hang(0)]);
        step(&mut app, "import", vec![Event::Imported(Some(file.clone()))]);
        step(&mut app, "remove", vec![Event::RemoveSensor(0)]);
        assert!(app.unsaved(), "sensors that are not saved are said to be");
        // the same file once more brings back the sensor removed, then nothing: no step
        step(&mut app, "import again", vec![Event::Imported(Some(file.clone()))]);
        let _ = app.update(Message::Fm(Event::Imported(Some(file))));
        assert!(app.fm.note.as_ref().is_some_and(|(_, said)| said.starts_with("0 ") && said.contains("; 2 ")), "{:?}", app.fm.note);
        let _ = std::fs::remove_dir_all(&folder);
        for before in states.iter().rev().skip(1) {
            let _ = app.update(Message::Undo);
            assert_eq!(app.fm.register, *before);
        }
        assert!(!app.modeller.history.can_undo() && !app.unsaved());
        for after in &states[1..] {
            let _ = app.update(Message::Redo);
            assert_eq!(app.fm.register, *after);
        }
        assert!(!app.modeller.history.can_redo());
    }

    #[test]
    fn the_latest_reading_is_the_latest_in_time_whatever_the_order_they_come_in() {
        let mut app = pumps();
        let (found, _) = read_csv("sensor;tijd;waarde\nT1;2-12-2026 08:00;22\nT1;28-11-2026 08:00;18\n").unwrap();
        assert_eq!(app.fm_take_readings(found), (2, 1));
        assert_eq!(app.fm.register.sensors[0].readings.last().map(|r| r.value), Some(22.0));
        // an older file later: two rows, one of them there already
        let (found, _) = read_csv("sensor;tijd;waarde\nT1;28-11-2026 08:00;18\nT1;2026-11-20T08:00:00Z;17\n").unwrap();
        assert_eq!(app.fm_take_readings(found), (1, 1));
        assert_eq!(app.fm.register.sensors[0].readings.iter().map(|r| r.value).collect::<Vec<_>>(), [17.0, 18.0, 22.0]);
    }

    #[test]
    fn the_elements_are_read_once_for_the_model_shown() {
        let mut app = pumps();
        let seen = app.fm_seen();
        assert_eq!((seen.assets.as_slice(), seen.keys.get("pump-2")), ([("IfcPump".to_string(), vec![1, 2])].as_slice(), Some(&2)));
        assert!(std::sync::Arc::ptr_eq(&seen, &app.fm_seen()), "asked again, it is what was read before");
        // another model is read anew
        let mut other = (**app.model.as_ref().unwrap()).clone();
        other.props.remove(&2);
        app.set_model(std::sync::Arc::new(other));
        assert_eq!(app.fm_seen().keys.get("pump-2"), None);
        assert!(app.sensor_element(&Sensor { element: "pump-1".into(), ..Sensor::default() }) == Some(1));
    }
}
