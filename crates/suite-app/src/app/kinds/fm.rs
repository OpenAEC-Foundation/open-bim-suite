//! Data types of the fm product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

use openaec_ui::design::widgets::Tone;
use openaec_ui::Language;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, Weak};

/// What FM keeps while the app runs: the register, the fields of the pane and what is shown.
#[derive(Debug, Default)]
pub struct Fm {
    pub register: Register,
    /// The name typed for a new sensor, and what it is to measure.
    pub name: String,
    pub kind: SensorKind,
    /// The value and the time typed for a reading of the picked sensor.
    pub value: String,
    pub at: String,
    /// The sensor picked in the list.
    pub picked: Option<usize>,
    /// The group of assets opened in the list.
    pub open_group: Option<String>,
    /// The kind of sensor whose values colour the model; None: the model as it is.
    pub shown: Option<SensorKind>,
    /// What the last action has to say.
    pub note: Option<(Tone, String)>,
    /// The language the pane and its notes speak (the shell sets it).
    pub lang: Language,
    /// Whether the register may differ from the one the history last saw.
    pub touched: bool,
    /// What FM read from the model shown, kept while that model is shown.
    pub seen: Mutex<Option<(Weak<crate::model::Model>, Arc<Seen>)>>,
}

/// What FM reads from a model: every element's properties are read for it, so it is kept.
#[derive(Debug, Default)]
pub struct Seen {
    /// Per kind of asset its elements.
    pub assets: Vec<(String, Vec<u64>)>,
    /// The element of each lasting key.
    pub keys: std::collections::HashMap<String, u64>,
}

/// The register at one step of the history. A step that left it as it was shares it with the
/// step before, and is then not compared reading by reading.
#[derive(Debug, Clone, Default)]
pub struct KeptRegister(pub Arc<Register>);

impl PartialEq for KeptRegister {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

/// A change in the FM pane.
#[derive(Debug, Clone)]
pub enum Event {
    PickGroup(String),
    Name(String),
    Kind(KindChoice),
    /// A sensor of the name and kind typed, on the element selected.
    AddSensor,
    PickSensor(usize),
    RemoveSensor(usize),
    /// The picked sensor goes onto the element selected.
    Hang(usize),
    Value(String),
    At(String),
    AddReading(usize),
    /// Readings from a CSV file: asks for it, then reads it.
    Import,
    Imported(Option<std::path::PathBuf>),
    Show(Option<SensorKind>),
    Dismiss,
}

/// The sensors of a project: what its file keeps of FM.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Register {
    pub sensors: Vec<Sensor>,
}

impl Register {
    pub fn is_empty(&self) -> bool {
        self.sensors.is_empty()
    }
}

/// What a sensor measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SensorKind {
    #[default]
    Temperature,
    Humidity,
    Co2,
    Energy,
    Occupancy,
    Other,
}

impl SensorKind {
    pub const ALL: [SensorKind; 6] = [SensorKind::Temperature, SensorKind::Humidity, SensorKind::Co2, SensorKind::Energy, SensorKind::Occupancy, SensorKind::Other];

    pub fn label(self, l: Language) -> &'static str {
        match self {
            SensorKind::Temperature => l.text("Temperatuur", "Temperature"),
            SensorKind::Humidity => l.text("Luchtvochtigheid", "Humidity"),
            SensorKind::Co2 => "CO₂",
            SensorKind::Energy => l.text("Energie", "Energy"),
            SensorKind::Occupancy => l.text("Bezetting", "Occupancy"),
            SensorKind::Other => l.text("Overig", "Other"),
        }
    }

    /// The unit its values are in.
    pub fn unit(self) -> &'static str {
        match self {
            SensorKind::Temperature => "°C",
            SensorKind::Humidity => "%",
            SensorKind::Co2 => "ppm",
            SensorKind::Energy => "kWh",
            SensorKind::Occupancy => "%",
            SensorKind::Other => "",
        }
    }

    /// The usual range of its values: blue at the low end, red at the high one. None: the range
    /// of the values there are.
    pub fn range(self) -> Option<(f64, f64)> {
        match self {
            SensorKind::Temperature => Some((16.0, 28.0)),
            SensorKind::Humidity => Some((20.0, 80.0)),
            SensorKind::Co2 => Some((400.0, 1500.0)),
            SensorKind::Occupancy => Some((0.0, 100.0)),
            SensorKind::Energy | SensorKind::Other => None,
        }
    }

    /// The kind a name in a file stands for, any case, in English or Dutch.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "temperature" | "temperatuur" | "temp" => Some(SensorKind::Temperature),
            "humidity" | "luchtvochtigheid" | "rh" | "vocht" => Some(SensorKind::Humidity),
            "co2" | "co₂" => Some(SensorKind::Co2),
            "energy" | "energie" | "kwh" => Some(SensorKind::Energy),
            "occupancy" | "bezetting" => Some(SensorKind::Occupancy),
            _ => None,
        }
    }
}

/// A kind of sensor in a list, with its name in the language shown.
#[derive(Debug, Clone, PartialEq)]
pub struct KindChoice(pub Option<SensorKind>, pub String);

impl std::fmt::Display for KindChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// A sensor: its name, what it measures, the element it hangs on (by its lasting key; empty:
/// on none yet) and what it measured, oldest first.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sensor {
    pub name: String,
    pub kind: SensorKind,
    pub element: String,
    pub readings: Vec<Reading>,
}

/// A value a sensor measured, and when (as the file or the person who typed it wrote the time).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Reading {
    pub at: String,
    pub value: f64,
}
