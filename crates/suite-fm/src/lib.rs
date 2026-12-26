//! Facility management (FM): the building's installations as a register of assets, sensors
//! linked to them and to rooms, and what the sensors measure, read from a file or typed, shown
//! over the model in colour.
//!
//! - The assets are the elements of the models open that are part of an installation: air
//!   handling and terminals, ducts and pipes, heaters, boilers, pumps, fans, valves, sanitary
//!   and electrical equipment, lights and sensors (by their IFC class, or the category their
//!   file gives), with the rooms. They are grouped by kind; a group picks its elements.
//! - A sensor has a name, what it measures and the element it hangs on (by the key the element
//!   keeps from one version of its file to the next: its GlobalId). Its readings are times and
//!   values, typed one at a time or read from a CSV file of sensor, time and value.
//! - With a kind of sensor shown, every element with such a sensor takes the colour of its
//!   latest value, from blue (low) through green to red (high) over the kind's usual range; the
//!   rest is see-through.
//! - The sensors and their readings are kept in the project file.

// the core of the application, under the paths the code of the product has always used
use suite_app::*;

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
use std::sync::Arc;

pub use crate::app::kinds::fm::SensorKind;

pub use crate::app::kinds::fm::Reading;

pub use crate::app::kinds::fm::Sensor;

pub use crate::app::kinds::fm::Register;

pub use crate::app::kinds::fm::Fm;

pub use crate::app::kinds::fm::Event;

pub use crate::app::kinds::fm::KindChoice;

pub use crate::app::kinds::fm::Seen;

fn go(e: Event) -> Message {
    Message::Fm(e)
}

/// The lists of the pane, made once per language: the kinds of sensor, and what the model can be
/// coloured by (nothing, or a kind).
fn lists(l: Language) -> &'static (Vec<KindChoice>, Vec<KindChoice>) {
    use std::sync::OnceLock;
    type Lists = (Vec<KindChoice>, Vec<KindChoice>);
    static MADE: [OnceLock<Lists>; 10] = [const { OnceLock::new() }; 10];
    let cell = &MADE[(l as usize).min(MADE.len() - 1)];
    cell.get_or_init(|| {
        let kinds: Vec<KindChoice> = SensorKind::ALL.iter().map(|k| KindChoice(Some(*k), k.label(l).to_string())).collect();
        let shows = std::iter::once(KindChoice(None, l.text("Niet kleuren", "No colours").to_string())).chain(kinds.iter().cloned()).collect();
        (kinds, shows)
    })
}

/// The IFC classes and file categories of installations, any case; a class that starts with
/// one of [`INSTALLATION_PREFIXES`] is one too.
const INSTALLATION_CLASSES: &[&str] = &[
    "ifcairterminal", "ifcairterminalbox", "ifcairtoairheatrecovery", "ifcboiler", "ifcburner", "ifcchiller", "ifccoil", "ifccompressor", "ifccondenser", "ifccooledbeam",
    "ifccoolingtower", "ifcdamper", "ifcductfitting", "ifcductsegment", "ifcductsilencer", "ifcelectricappliance", "ifcelectricdistributionboard", "ifcelectricgenerator",
    "ifcelectricmotor", "ifcevaporativecooler", "ifcevaporator", "ifcfan", "ifcfilter", "ifcfiresuppressionterminal", "ifcflowmeter", "ifcheatexchanger", "ifchumidifier",
    "ifclamp", "ifclightfixture", "ifcoutlet", "ifcpipefitting", "ifcpipesegment", "ifcpump", "ifcsanitaryterminal", "ifcsensor", "ifcspaceheater", "ifcswitchingdevice",
    "ifctank", "ifctransformer", "ifcunitaryequipment", "ifcvalve", "ifcwasteterminal", "ifccabletraysegment", "ifccablecarriersegment", "ifccablecarrierfitting",
    "ifccablesegment", "ifcalarm", "ifcactuator", "ifccontroller", "ifcmedicaldevice", "ifccommunicationsappliance", "ifcaudiovisualappliance", "ifcprotectivedevice",
    // file categories
    "mechanical equipment", "air terminals", "ducts", "duct fittings", "flex ducts", "pipes", "pipe fittings", "flex pipes", "plumbing fixtures", "sprinklers",
    "lighting fixtures", "electrical equipment", "electrical fixtures", "cable trays", "conduits", "fire alarm devices", "communication devices", "data devices",
    "security devices", "nurse call devices", "lighting devices", "mechanical control devices",
];

/// Classes that start with these are installations: the distribution elements of IFC 2x3 and 4.
const INSTALLATION_PREFIXES: &[&str] = &["ifcflow", "ifcdistribution", "ifcenergyconversion"];

/// Whether an element of this class (its IFC class or its file's category) is part of an
/// installation, or a room.
pub fn is_asset(class: &str) -> bool {
    let c = class.trim().to_ascii_lowercase();
    // "IfcPump" and "IfcPumpType" alike, and "Pipes" as "pipes"
    let bare = c.strip_suffix("type").unwrap_or(&c);
    c == "ifcspace" || INSTALLATION_CLASSES.contains(&c.as_str()) || INSTALLATION_CLASSES.contains(&bare) || INSTALLATION_PREFIXES.iter().any(|p| c.starts_with(p))
}

/// What an element of the model is called in a list: its name, else its class and number.
fn element_name(model: &Model, id: u64) -> String {
    let props = model.element_props(id);
    let field = |k: &str| props.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone()).filter(|v| !v.trim().is_empty());
    field("Name").unwrap_or_else(|| format!("{} #{id}", field("IfcType").unwrap_or_default()))
}

/// The key an element keeps from one version of its file to the next: its GlobalId, else its
/// number in the model.
fn lasting_key(model: &Model, id: u64) -> String {
    let props = model.element_props(id);
    props.iter().find(|(k, _)| k == "GlobalId").map(|(_, v)| v.clone()).filter(|v| !v.is_empty()).unwrap_or_else(|| format!("#{id}"))
}

/// The class of an element: its IFC class, else the category its file gives, else its layer.
fn class_of(model: &Model, id: u64, layer: usize) -> String {
    let props = model.element_props(id);
    let field = |k: &str| props.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone()).filter(|v| !v.trim().is_empty());
    field("IfcType").or_else(|| field("category")).or_else(|| model.layers.get(layer).map(|l| l.name.clone())).unwrap_or_default()
}

/// A colour from blue (0) through green (0.5) to red (1).
fn heat(t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0) as f32;
    let (r, g, b) = if t < 0.5 { (0.0, t * 2.0, 1.0 - t * 2.0) } else { ((t - 0.5) * 2.0, 1.0 - (t - 0.5) * 2.0, 0.0) };
    [(r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8]
}

/// The text of a file of readings: UTF-8 or, with its mark, UTF-16 (a spreadsheet's Unicode
/// text); bytes that are neither are read as Latin-1.
pub fn text_of_bytes(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| String::from_utf16_lossy(&rest.chunks_exact(2).map(|pair| unit([pair[0], pair[1]])).collect::<Vec<_>>());
    match bytes {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => std::str::from_utf8(bytes).map_or_else(|_| bytes.iter().map(|b| char::from(*b)).collect(), str::to_string),
    }
}

/// The cells of a row, `split` apart; a cell between quotes may hold that character, and a quote
/// in it stands twice.
fn cells_of(line: &str, split: char) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let cell = cells.last_mut().expect("a cell");
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted || cell.trim().is_empty() => quoted = !quoted,
            c if c == split && !quoted => cells.push(String::new()),
            c => cell.push(c),
        }
    }
    cells.iter().map(|cell| cell.trim().to_string()).collect()
}

/// The moment a time as written stands for, in seconds since 1970 (UTC where it does not say its
/// zone): `2026-11-28T08:00:00Z`, `2026-11-28 08:00+01:00`, `28-11-2026 08:00` or `28/11/2026`.
/// `None` for words that are no date.
fn moment(at: &str) -> Option<i64> {
    let at = at.trim();
    let (date, time) = at.split_once(['T', ' ']).unwrap_or((at, ""));
    let parts: Vec<&str> = date.split(['-', '/', '.']).collect();
    let [a, b, c] = parts[..] else { return None };
    let number = |s: &str| s.parse::<u32>().ok().map(i64::from);
    let (year, mut month, mut day) = if a.len() == 4 { (number(a)?, number(b)?, number(c)?) } else { (number(c).filter(|_| c.len() == 4)?, number(b)?, number(a)?) };
    // the month first, where it cannot be read otherwise
    if month > 12 && day <= 12 {
        std::mem::swap(&mut month, &mut day);
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // a civil date to the days since 1970 (H. Hinnant's algorithm)
    let y = year - i64::from(month <= 2);
    let (era, mp) = (y.div_euclid(400), (month + 9) % 12);
    let yoe = y - era * 400;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + day - 1 - 719_468;
    // the clock, with the zone it is in
    let time = time.trim();
    let (clock, zone) = time.find(['Z', 'z', '+', '-']).map_or((time, ""), |i| time.split_at(i));
    let of_clock = |clock: &str| -> Option<i64> {
        let mut seconds = 0;
        for (part, unit) in clock.trim().split(':').zip([3600, 60, 1]) {
            seconds += (part.parse::<f64>().ok().filter(|v| (0.0..100.0).contains(v))? as i64) * unit;
        }
        Some(seconds)
    };
    let clock = if clock.trim().is_empty() { 0 } else { of_clock(clock)? };
    let zone = match zone.chars().next() {
        Some(sign @ ('+' | '-')) => {
            let digits = &zone[1..];
            let offset = if digits.contains(':') || digits.len() < 4 { of_clock(digits)? } else { of_clock(&format!("{}:{}", digits.get(..2)?, digits.get(2..)?))? };
            if sign == '-' { -offset } else { offset }
        }
        _ => 0,
    };
    Some(days * 86_400 + clock - zone)
}

/// Puts readings in the order of their moments, the oldest first; one whose time cannot be read
/// stays after the one it stands after.
fn in_order(readings: &mut Vec<Reading>) {
    let mut last = i64::MIN;
    let mut keyed: Vec<(i64, Reading)> = std::mem::take(readings)
        .into_iter()
        .map(|reading| {
            last = moment(&reading.at).unwrap_or(last);
            (last, reading)
        })
        .collect();
    keyed.sort_by_key(|(at, _)| *at);
    readings.extend(keyed.into_iter().map(|(_, reading)| reading));
}

/// The readings of a CSV text: per sensor name, its kind where a column says it, and its
/// readings. The first row names the columns (sensor or name, time or timestamp, value, and
/// kind if there is one; in English or Dutch; a date and a time of day may each have their own);
/// comma, semicolon or tab apart. Rows that cannot be read are counted, not taken.
pub fn read_csv(text: &str) -> Result<(BTreeMap<String, (Option<SensorKind>, Vec<Reading>)>, usize), String> {
    let mut lines = text.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty());
    let head = lines.next().ok_or("the file is empty")?;
    let split = [';', '\t'].into_iter().find(|c| head.contains(*c)).unwrap_or(',');
    let columns: Vec<String> = cells_of(head, split).iter().map(|c| c.to_ascii_lowercase()).collect();
    let find = |names: &[&str]| columns.iter().position(|c| names.contains(&c.as_str()));
    let sensor = find(&["sensor", "name", "naam", "id"]).ok_or("no column of the sensor (sensor or name)")?;
    let time = find(&["time", "timestamp", "tijd", "datetime", "date", "datum"]).ok_or("no column of the time (time or timestamp)")?;
    // the day in a column of its own, beside the time of day
    let day = find(&["date", "datum"]).zip(find(&["time", "tijd"]));
    let value = find(&["value", "waarde", "reading", "meting"]).ok_or("no column of the value (value)")?;
    let kind = find(&["kind", "type", "soort", "unit", "eenheid"]);
    let mut out: BTreeMap<String, (Option<SensorKind>, Vec<Reading>)> = BTreeMap::new();
    let mut unread = 0;
    for line in lines {
        let cells = cells_of(line, split);
        // a decimal comma where the cells are apart by semicolons, or between quotes
        let number = cells.get(value).and_then(|v| v.replace(',', ".").parse::<f64>().ok()).filter(|v| v.is_finite());
        let at = match day {
            Some((date, clock)) => cells.get(date).zip(cells.get(clock)).map(|(date, clock)| format!("{date} {clock}").trim().to_string()),
            None => cells.get(time).cloned(),
        };
        match (cells.get(sensor).filter(|s| !s.is_empty()), at.filter(|at| !at.is_empty()), number) {
            (Some(name), Some(at), Some(v)) => {
                let entry = out.entry(name.to_string()).or_default();
                if entry.0.is_none() {
                    entry.0 = kind.and_then(|k| cells.get(k)).and_then(|k| SensorKind::parse(k));
                }
                entry.1.push(Reading { at, value: v });
            }
            _ => unread += 1,
        }
    }
    Ok((out, unread))
}

/// The assets of a model: per kind, its elements (each once, in the order they are drawn).
fn assets_of(model: &Model) -> Vec<(String, Vec<u64>)> {
    let mut groups: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    for (l, layer) in model.layers.iter().enumerate().filter(|(_, layer)| !layer.points) {
        for &(id, ..) in &layer.elements {
            if !seen.insert(id) {
                continue;
            }
            let class = class_of(model, id, l);
            if is_asset(&class) {
                groups.entry(class).or_default().push(id);
            }
        }
    }
    groups.into_iter().collect()
}

#[easy_ext::ext(FmExt)]
pub impl App {
    /// What FM reads from the models open, read once for the model shown: the properties of every
    /// element are gone through for it, and the pane and the colours ask it at every message.
    fn fm_seen(&self) -> Arc<Seen> {
        let Some(model) = self.model.as_ref() else { return Arc::default() };
        let mut kept = self.fm.seen.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, seen)) = kept.as_ref().filter(|(of, _)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(model))) {
            return seen.clone();
        }
        let mut keys = std::collections::HashMap::new();
        for &id in model.props.keys() {
            keys.entry(lasting_key(model, id)).and_modify(|kept: &mut u64| *kept = id.min(*kept)).or_insert(id);
        }
        let seen = Arc::new(Seen { assets: assets_of(model), keys });
        *kept = Some((Arc::downgrade(model), seen.clone()));
        seen
    }

    /// The assets of the models open: per kind, its elements (each once, in the order they are
    /// drawn).
    fn fm_assets(&self) -> Vec<(String, Vec<u64>)> {
        self.fm_seen().assets.clone()
    }

    /// The element of the model shown that a sensor hangs on.
    fn sensor_element(&self, sensor: &Sensor) -> Option<u64> {
        let model = self.model.as_ref()?;
        if sensor.element.is_empty() {
            return None;
        }
        if let Some(id) = sensor.element.strip_prefix('#').and_then(|n| n.parse::<u64>().ok()) {
            return model.props.contains_key(&id).then_some(id);
        }
        self.fm_seen().keys.get(&sensor.element).copied()
    }

    /// The looks of the units while a kind of sensor is shown: each element with such a sensor
    /// in the colour of its latest value, the rest see-through. None when no kind is shown.
    fn fm_looks_impl(&self, units: usize, owner: impl Fn(usize) -> Option<crate::explode::UnitOwner>) -> Option<Vec<[f32; 4]>> {
        let kind = self.fm.shown?;
        let latest: Vec<(u64, f64)> = self
            .fm
            .register
            .sensors
            .iter()
            .filter(|s| s.kind == kind)
            .filter_map(|s| Some((self.sensor_element(s)?, s.readings.last()?.value)))
            .collect();
        let (lo, hi) = kind.range().unwrap_or_else(|| {
            let lo = latest.iter().map(|(_, v)| *v).fold(f64::INFINITY, f64::min);
            let hi = latest.iter().map(|(_, v)| *v).fold(f64::NEG_INFINITY, f64::max);
            if lo.is_finite() && hi > lo { (lo, hi) } else { (lo.min(0.0), lo.max(0.0) + 1.0) }
        });
        let by_element: std::collections::HashMap<u64, f64> = latest.into_iter().collect();
        let pack = |[r, g, b]: [u8; 3]| ((u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)) + 1) as f32;
        let context = pack([170, 170, 175]);
        Some(
            (0..units)
                .map(|u| {
                    if u == 0 {
                        return [0.0; 4];
                    }
                    match owner(u) {
                        Some(crate::explode::UnitOwner::Element(id)) => match by_element.get(&id) {
                            Some(v) => [pack(heat((v - lo) / (hi - lo))), 0.0, 0.0, 0.0],
                            None => [context, 0.0, 0.85, 0.0],
                        },
                        _ => [context, 0.0, 0.85, 0.0],
                    }
                })
                .collect(),
        )
    }

    fn fm_update(&mut self, event: Event) -> Task<Message> {
        let l = self.fm_language();
        let fm = &mut self.fm;
        match event {
            Event::PickGroup(group) => {
                let ids = self.fm_assets().into_iter().find(|(g, _)| *g == group).map(|(_, ids)| ids).unwrap_or_default();
                self.fm.open_group = if self.fm.open_group.as_deref() == Some(&group) { None } else { Some(group) };
                self.sel.clear();
                self.sel.extend(ids.into_iter().map(Pickable::Element));
                self.selection_changed();
            }
            Event::Name(name) => fm.name = name,
            Event::Kind(choice) => fm.kind = choice.0.unwrap_or_default(),
            Event::AddSensor => {
                let name = fm.name.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                if fm.register.sensors.iter().any(|s| s.name == name) {
                    fm.note = Some((Tone::Warning, l.text("Er is al een sensor met deze naam.", "There is a sensor of this name already.").to_string()));
                    return Task::none();
                }
                let element = self.fm_selected_key().unwrap_or_default();
                let fm = &mut self.fm;
                fm.register.sensors.push(Sensor { name, kind: fm.kind, element, readings: Vec::new() });
                fm.touched = true;
                fm.picked = Some(fm.register.sensors.len() - 1);
                fm.name.clear();
                fm.note = None;
            }
            Event::PickSensor(k) => {
                fm.picked = if fm.picked == Some(k) { None } else { Some(k) };
                // its element selected, so it shows where it hangs
                if let Some(id) = fm.picked.and_then(|k| self.fm.register.sensors.get(k)).and_then(|s| self.sensor_element(s)) {
                    self.sel.clear();
                    self.sel.extend([Pickable::Element(id)]);
                    self.selection_changed();
                }
            }
            Event::RemoveSensor(k) => {
                if k < fm.register.sensors.len() {
                    fm.register.sensors.remove(k);
                    fm.picked = None;
                    fm.touched = true;
                }
            }
            Event::Hang(k) => {
                let key = self.fm_selected_key();
                match (key, self.fm.register.sensors.get_mut(k)) {
                    (Some(key), Some(sensor)) => {
                        sensor.element = key;
                        self.fm.touched = true;
                    }
                    _ => self.fm.note = Some((Tone::Warning, l.text("Selecteer eerst het element waar de sensor aan hangt.", "Select the element the sensor hangs on first.").to_string())),
                }
            }
            Event::Value(v) => fm.value = v,
            Event::At(v) => fm.at = v,
            Event::AddReading(k) => {
                let value = crate::document::typed_number(&fm.value);
                let at = if fm.at.trim().is_empty() { crate::export::ifcx::timestamp() } else { fm.at.trim().to_string() };
                match (value, fm.register.sensors.get_mut(k)) {
                    (Some(value), Some(sensor)) => {
                        sensor.readings.push(Reading { at, value });
                        in_order(&mut sensor.readings);
                        fm.value.clear();
                        fm.at.clear();
                        fm.touched = true;
                    }
                    _ => fm.note = Some((Tone::Warning, l.text("Typ een getal als waarde.", "Type a number as the value.").to_string())),
                }
            }
            Event::Import => {
                #[cfg(not(target_arch = "wasm32"))]
                return Task::perform(
                    async { rfd::AsyncFileDialog::new().add_filter("CSV", &["csv", "txt"]).pick_file().await.map(|f| f.path().to_path_buf()) },
                    |path| Message::Fm(Event::Imported(path)),
                );
            }
            Event::Imported(None) => {}
            Event::Imported(Some(path)) => {
                let text = std::fs::read(&path).map(|bytes| text_of_bytes(&bytes)).map_err(|e| e.to_string());
                let note = match text.and_then(|t| read_csv(&t)) {
                    Ok((found, unread)) => {
                        let read: usize = found.values().map(|(_, readings)| readings.len()).sum();
                        let (count, sensors) = self.fm_take_readings(found);
                        let mut said = format!("{count} {} {sensors} {}", l.text("meetwaarden van", "readings of"), l.text("sensoren ingelezen", "sensors read"));
                        if read > count {
                            said.push_str(&format!("; {} {}", read - count, l.text("waren er al", "were there already")));
                        }
                        if unread > 0 {
                            said.push_str(&format!("; {unread} {}", l.text("regels niet leesbaar", "rows could not be read")));
                        }
                        (if unread > 0 { Tone::Warning } else { Tone::Success }, said)
                    }
                    Err(e) => (Tone::Error, format!("{}: {e}", l.text("Niet ingelezen", "Not read"))),
                };
                self.fm.note = Some(note);
            }
            Event::Show(kind) => {
                self.fm.shown = kind;
                self.update_units();
            }
            Event::Dismiss => fm.note = None,
        }
        // what the model shows follows the readings
        if self.fm.shown.is_some() {
            self.update_units();
        }
        Task::none()
    }

    /// Readings read from a file go to the sensors of their names, in the order of their times;
    /// one a sensor has already (the same time and value: a file read again) is left out. A name
    /// the register lacks is a new sensor, on no element yet. How many readings came in, of how
    /// many sensors.
    fn fm_take_readings(&mut self, found: BTreeMap<String, (Option<SensorKind>, Vec<Reading>)>) -> (usize, usize) {
        let (mut count, sensors) = (0, found.len());
        for (name, (kind, readings)) in found {
            let register = &mut self.fm.register;
            let k = register.sensors.iter().position(|s| s.name == name).unwrap_or_else(|| {
                register.sensors.push(Sensor { name, kind: kind.unwrap_or(SensorKind::Other), element: String::new(), readings: Vec::new() });
                register.sensors.len() - 1
            });
            let kept = &mut register.sensors[k].readings;
            let mut there: std::collections::HashSet<(String, u64)> = kept.iter().map(|r| (r.at.clone(), r.value.to_bits())).collect();
            let before = kept.len();
            kept.extend(readings.into_iter().filter(|r| there.insert((r.at.clone(), r.value.to_bits()))));
            count += kept.len() - before;
            in_order(kept);
        }
        self.fm.touched = true;
        (count, sensors)
    }

    /// The lasting key of the one element selected.
    fn fm_selected_key(&self) -> Option<String> {
        let model = self.model.as_ref()?;
        match self.sel.items() {
            [Pickable::Element(id)] => Some(lasting_key(model, *id)),
            _ => None,
        }
    }

    /// The language the pane speaks.
    fn fm_language(&self) -> Language {
        self.fm.lang
    }

    /// The FM pane: the assets by kind, the sensors with their latest values, and the readings.
    fn fm_pane(&self, look: Look, p: Palette, l: Language) -> Element<'_, Message> {
        let fm = &self.fm;
        let mut out = column![].spacing(6);
        if let Some((tone, said)) = &fm.note {
            out = out.push(
                row![w::body(look, said.clone()).color(tone.color(look)).width(Length::Fill), w::button(look, "×", K::Quiet, D::Compact, None, Some(go(Event::Dismiss)))]
                    .spacing(4)
                    .align_y(Alignment::Center),
            );
        }
        // the assets
        out = out.push(w::heading(look, l.text("Installaties", "Installations"), 13.0));
        let seen = self.fm_seen();
        let assets = &seen.assets;
        if assets.is_empty() {
            out = out.push(w::secondary(look, l.text(
                "Geen installaties in de geopende modellen: open een model met installaties (luchtbehandeling, leidingen, radiatoren, pompen) of ruimtes.",
                "No installations in the models open: open a model with installations (air handling, pipes, heaters, pumps) or rooms.",
            )));
        }
        for (group, ids) in assets {
            let open = fm.open_group.as_deref() == Some(group.as_str());
            let g = group.clone();
            let line = row![text_of(look, group.clone()).width(Length::Fill), w::secondary(look, ids.len().to_string())].spacing(6).align_y(Alignment::Center);
            out = out.push(button(line).width(Length::Fill).padding([3, 6]).style(move |_, s| p.ribbon_button(open, s)).on_press(go(Event::PickGroup(g))));
            if open {
                let model = self.model.as_ref();
                for &id in ids.iter().take(40) {
                    out = out.push(container(w::secondary(look, model.map(|m| element_name(m, id)).unwrap_or_default())).padding(iced::Padding { left: 14.0, ..iced::Padding::ZERO }));
                }
                if ids.len() > 40 {
                    out = out.push(container(w::secondary(look, format!("+ {}", ids.len() - 40))).padding(iced::Padding { left: 14.0, ..iced::Padding::ZERO }));
                }
            }
        }
        // the sensors
        let (kinds, shows) = lists(l);
        let kind_now = kinds.iter().find(|c| c.0 == Some(fm.kind)).cloned();
        out = out
            .push(w::divider(look))
            .push(w::heading(look, l.text("Sensoren", "Sensors"), 13.0))
            .push(
                row![
                    container(w::text_field(look, l.text("Naam van de sensor", "Name of the sensor"), &fm.name, Some(|t: String| go(Event::Name(t))), D::Compact, None)).width(Length::FillPortion(3)),
                    container(named(w::select(look, kinds, kind_now, |c: KindChoice| go(Event::Kind(c)), D::Compact), Node::new(Role::ComboBox, l.text("Soort sensor", "Kind of sensor")))).width(Length::FillPortion(2)),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .push(w::button(look, l.text("Sensor toevoegen aan selectie", "Add sensor to selection"), K::Secondary, D::Compact, None, (!fm.name.trim().is_empty()).then(|| go(Event::AddSensor))));
        if fm.register.sensors.is_empty() {
            out = out.push(w::secondary(look, l.text(
                "Nog geen sensoren. Selecteer een installatie of ruimte, geef de sensor een naam en voeg hem toe; of lees meetwaarden in uit een CSV-bestand.",
                "No sensors yet. Select an installation or room, name the sensor and add it; or read readings from a CSV file.",
            )));
        }
        let model = self.model.as_ref();
        for (k, sensor) in fm.register.sensors.iter().enumerate() {
            let picked = fm.picked == Some(k);
            let on = self.sensor_element(sensor).and_then(|id| model.map(|m| element_name(m, id)));
            let latest = sensor.readings.last().map_or_else(|| "—".to_string(), |r| format!("{} {}", trim_number(r.value), sensor.kind.unit()));
            let line = column![
                row![text_of(look, sensor.name.clone()).width(Length::Fill), w::secondary(look, latest.clone())].spacing(6),
                w::secondary(look, format!("{} · {}", sensor.kind.label(l), on.unwrap_or_else(|| l.text("aan geen element", "on no element").to_string()))),
            ]
            .spacing(1);
            // (named for a screen reader and for a control from outside: the sensor, whether it is
            // the one picked, and what it read last)
            out = out.push(named(
                button(line).width(Length::Fill).padding([3, 6]).style(move |_, s| p.ribbon_button(picked, s)).on_press(go(Event::PickSensor(k))),
                Node::new(Role::Row, sensor.name.clone()).selected(picked).value(latest),
            ));
            if picked {
                let mut detail = column![
                    row![
                        container(w::text_field(look, l.text("Waarde", "Value"), &fm.value, Some(|t: String| go(Event::Value(t))), D::Compact, None)).width(Length::FillPortion(2)),
                        container(w::text_field(look, l.text("Tijd (leeg: nu)", "Time (empty: now)"), &fm.at, Some(|t: String| go(Event::At(t))), D::Compact, None)).width(Length::FillPortion(3)),
                        w::button(look, l.text("Toevoegen", "Add"), K::Secondary, D::Compact, None, Some(go(Event::AddReading(k)))),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    row![
                        w::button(look, l.text("Aan selectie hangen", "Hang on selection"), K::Quiet, D::Compact, None, Some(go(Event::Hang(k)))),
                        Space::new().width(Length::Fill),
                        w::button(look, l.text("Weg", "Remove"), K::Quiet, D::Compact, None, Some(go(Event::RemoveSensor(k)))),
                    ]
                    .spacing(4),
                ]
                .spacing(4);
                for r in sensor.readings.iter().rev().take(8) {
                    detail = detail.push(row![w::secondary(look, r.at.clone()).width(Length::Fill), w::secondary(look, format!("{} {}", trim_number(r.value), sensor.kind.unit()))].spacing(6));
                }
                out = out.push(container(detail).padding(iced::Padding { left: 10.0, ..iced::Padding::ZERO }));
            }
        }
        // the readings over the model
        let shown = shows.iter().find(|c| c.0 == fm.shown).cloned();
        out = out
            .push(w::divider(look))
            .push(w::heading(look, l.text("Meetwaarden", "Readings"), 13.0))
            .push(row![w::secondary(look, l.text("Kleuren op", "Colour by")).width(90), container(named(w::select(look, shows, shown, |c: KindChoice| go(Event::Show(c.0)), D::Compact), Node::new(Role::ComboBox, l.text("Kleuren op", "Colour by")))).width(Length::Fill)].spacing(4).align_y(Alignment::Center));
        #[cfg(not(target_arch = "wasm32"))]
        {
            out = out.push(w::button(look, l.text("Meetwaarden inlezen (CSV)…", "Read readings (CSV)…"), K::Secondary, D::Compact, None, Some(go(Event::Import))));
        }
        out.push(w::secondary(look, l.text(
            "CSV: een kop met sensor, tijd en waarde (en eventueel soort); komma of puntkomma. Live koppelingen (MQTT, BACnet, web-API) volgen.",
            "CSV: a header with sensor, time and value (and kind if there is one); comma or semicolon. Live links (MQTT, BACnet, web API) are to come.",
        )))
        .into()
    }
}

/// A number as short as it says it: no trailing zeros.
fn trim_number(v: f64) -> String {
    crate::document::short_number(v, 2)
}

fn text_of<'a>(look: Look, s: String) -> iced::widget::Text<'a> {
    w::body(look, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installations_and_rooms_are_assets_and_walls_are_not() {
        for class in ["IfcPump", "IfcPumpType", "IfcFlowTerminal", "IfcDistributionControlElement", "IfcSpace", "Mechanical Equipment", "Pipes", "IfcAirTerminal"] {
            assert!(is_asset(class), "{class}");
        }
        for class in ["IfcWall", "IfcSlab", "IfcBeam", "Walls", "IfcDoor"] {
            assert!(!is_asset(class), "{class}");
        }
    }

    #[test]
    fn a_csv_of_sensor_time_and_value_is_read_with_its_kinds_and_says_what_it_could_not() {
        let text = "Sensor;Tijd;Waarde;Soort\nT-01;2026-11-28 08:00;19,5;temperatuur\nT-01;2026-11-28 09:00;20,1;temperatuur\nCO2-3;2026-11-28 09:00;812;co2\nbad;row\n";
        let (found, unread) = read_csv(text).unwrap();
        assert_eq!(unread, 1);
        let (kind, readings) = &found["T-01"];
        assert_eq!((*kind, readings.len(), readings[1].value), (Some(SensorKind::Temperature), 2, 20.1));
        assert_eq!(found["CO2-3"].0, Some(SensorKind::Co2));
        assert!(read_csv("a,b\n1,2").is_err(), "no sensor column");
    }

    #[test]
    fn a_csv_with_quotes_tabs_or_a_date_beside_the_time_is_read_too() {
        // what a spreadsheet writes: a mark in front, a name with the separator in it, a decimal
        // comma between quotes
        let (found, unread) = read_csv("\u{feff}\"Sensor\",\"Time\",\"Value\"\r\n\"Room 1, north\",2026-11-28T08:00,\"19,5\"\r\n\"The \"\"old\"\" one\",2026-11-28T08:00,20\r\n").unwrap();
        assert_eq!((found["Room 1, north"].1[0].value, found["The \"old\" one"].1[0].value, unread), (19.5, 20.0, 0));
        let (found, _) = read_csv("naam\tdatum\ttijd\twaarde\nT-01\t28-11-2026\t08:15\t19,5\n").unwrap();
        assert_eq!(found["T-01"].1, [Reading { at: "28-11-2026 08:15".into(), value: 19.5 }]);
        // a file with nothing in it, with a head only, and with an empty time
        assert!(read_csv("").is_err() && read_csv("\n\n").is_err());
        assert_eq!(read_csv("sensor;tijd;waarde\n").unwrap().0.len(), 0);
        assert_eq!(read_csv("sensor;tijd;waarde\nT-01;;19,5\n").unwrap().1, 1);
    }

    #[test]
    fn the_bytes_of_a_file_are_utf8_utf16_or_latin1() {
        assert_eq!(text_of_bytes("CO₂".as_bytes()), "CO₂");
        assert_eq!(text_of_bytes(&[b'c', b'a', b'f', 0xE9]), "café");
        assert_eq!(text_of_bytes(&[0xFF, 0xFE, b'T', 0, 0xE9, 0]), "Té");
        assert_eq!(text_of_bytes(&[0xFE, 0xFF, 0, b'T']), "T");
        assert_eq!(text_of_bytes(&[]), "");
    }

    #[test]
    fn a_time_is_a_moment_however_it_is_written() {
        assert_eq!(moment("1970-01-01"), Some(0));
        // the leap day of 2024: 19 782 days after 1970
        assert_eq!(moment("2024-02-29T12:00:00Z"), Some(19_782 * 86_400 + 43_200));
        let eight = moment("2026-11-28T08:00:00Z").unwrap();
        for same in ["2026-11-28 08:00", "2026-11-28T08:00", "28-11-2026 08:00", "28/11/2026 08:00:00", "28.11.2026 08:00", "11/28/2026 08:00", "2026-11-28T09:00+01:00", "2026-11-28T09:00:00+0100", "2026-11-28T06:30:00.500-01:30"] {
            assert_eq!(moment(same), Some(eight), "{same}");
        }
        // what the app writes itself is read back
        assert_eq!(moment(&crate::export::ifcx::timestamp_of(1_800_000_123)), Some(1_800_000_123));
        for no in ["", "this morning", "2026-13-40", "08:00", "1-2", "2026-11-28 25x"] {
            assert_eq!(moment(no), None, "{no}");
        }
    }

    #[test]
    fn readings_stand_in_the_order_of_their_times() {
        let of = |times: &[&str]| -> Vec<String> {
            let mut readings = times.iter().map(|at| Reading { at: at.to_string(), value: 1.0 }).collect();
            in_order(&mut readings);
            readings.into_iter().map(|r| r.at).collect()
        };
        // day first and year first in one list; a list as text would put 2-12 before 28-11
        assert_eq!(of(&["2-12-2026", "28-11-2026", "2026-11-30"]), ["28-11-2026", "2026-11-30", "2-12-2026"]);
        // one that is no time stays after the one before it
        assert_eq!(of(&["2026-12-02", "later", "2026-12-01"]), ["2026-12-01", "2026-12-02", "later"]);
    }

    #[test]
    fn the_colour_goes_from_blue_through_green_to_red() {
        assert_eq!(heat(0.0), [0, 0, 255]);
        assert_eq!(heat(0.5), [0, 255, 0]);
        assert_eq!(heat(1.0), [255, 0, 0]);
    }
}
