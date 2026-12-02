#![allow(unused_imports, dead_code)]
use suite_fm::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message};
use crate::model::Model;
use crate::selection::Pickable;
use iced::widget::{button, column, container, row, Space};
use iced::{Alignment, Element, Length, Task};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D, Tone};
use openaec_ui::design::a11y::{node as named, Node, Role};
use openaec_ui::design::Look;
use openaec_ui::Language;
use crate::theme::Palette;
use std::collections::BTreeMap;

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

}
