//! The sun of the 3D view: over the place the model lies, at the day and the time set in the
//! settings, turned to the model's true north. It lights the model and throws its shadows.

use crate::app::common::origin;
use crate::app::{App, Message};
use glam::{DQuat, Vec3};
use iced::widget::{column, Column};
use openaec_ui::design::{widgets as w, Look};
use openaec_ui::Language;
use suite_domain::view3d::sun::{Sun, PLACE};

/// Its day and time as a person says them: "21 juni", "14:30".
pub fn said(sun: Sun, l: Language) -> (String, String) {
    const DUTCH: [&str; 12] = ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"];
    const ENGLISH: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (month, day) = sun.date();
    (format!("{day} {}", l.text(DUTCH[month], ENGLISH[month])), format!("{:02}:{:02}", sun.minutes / 60, sun.minutes % 60))
}

impl App {
    /// The model that says where the sun stands over, and that place.
    fn sun_place(&self) -> Option<(&crate::app::ModelEntry, (f64, f64))> {
        self.models.iter().find_map(|entry| Some((entry, App::located(entry)?)))
    }

    /// The shadows among the properties of the 3D view: the soft ones, and those of the sun with
    /// its day and time while it is on.
    pub fn shadow_rows(&self, look: Look, l: Language) -> Column<'static, Message> {
        let mut rows = column![
            w::checkbox(look, l.text("Omgevingsschaduw tonen", "Show ambient shadows"), self.ambient, Some(|_| Message::ToggleAmbient)),
            w::checkbox(look, l.text("Zon met slagschaduw tonen", "Show the sun with its shadows"), self.sun.on, Some(|_| Message::ToggleSun)),
        ]
        .spacing(6);
        let Some(towards) = self.sun_towards() else { return rows };
        let (day, time) = said(self.sun, l);
        rows = rows
            .push(w::slider_row(look, l.text("Datum van de zon", "Date of the sun"), 1.0..=365.0, 1.0, f32::from(self.sun.day), |v| Message::SunDay(v as u16), &day))
            // by the quarter of an hour
            .push(w::slider_row(look, l.text("Tijd van de zon", "Time of the sun"), 0.0..=95.0, 1.0, f32::from(self.sun.minutes / 15), |v| Message::SunTime(v as u16 * 15), &time));
        let place = match self.sun_place() {
            Some((entry, (lat, lon))) => format!("{} {} ({lat:.3}°, {lon:.3}°).", l.text("De zon staat boven de plaats van", "The sun stands over the place of"), entry.model.file_name()),
            None => l.text("Geen model zegt waar het ligt: de zon staat boven het midden van Nederland, met het noorden langs de y-as.", "No model says where it lies: the sun stands over the middle of the Netherlands, with the north along the y axis.").into(),
        };
        rows = rows.push(w::note(look, &place));
        if towards.z <= 0.0 {
            rows = rows.push(w::note(look, l.text("De zon is op dit tijdstip onder.", "The sun is down at this time.")));
        }
        rows
    }

    /// Towards the sun in the 3D view (world, of length 1), while it is on. It stands as over
    /// the first model whose file says where it lies, else as over the middle of the
    /// Netherlands with the north along y.
    pub fn sun_towards(&self) -> Option<Vec3> {
        self.sun.on.then(|| {
            let placed = self.sun_place();
            let place = placed.map_or(PLACE, |(_, at)| at);
            let north = placed.or_else(|| self.models.first().map(|entry| (entry, PLACE))).map_or(0.0, |(entry, _)| {
                let info = &entry.model.project.info;
                // (a map conversion says how the file's x axis is turned from east)
                entry.placed.turned + origin::true_north(info).or_else(|| Some(-origin::map_rotation(info)?)).unwrap_or(0.0)
            });
            (DQuat::from_rotation_z(north.to_radians()) * self.sun.over(place)).as_vec3()
        })
    }
}
