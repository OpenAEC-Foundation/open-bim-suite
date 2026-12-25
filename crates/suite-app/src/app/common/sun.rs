//! The sun of the 3D view: over the place the model lies, at the day and the time set in the
//! settings, turned to the model's true north. It lights the model and throws its shadows.

use crate::app::common::origin;
use crate::app::App;
use glam::{DQuat, Vec3};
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
    /// Towards the sun in the 3D view (world, of length 1), while it is on. It stands as over
    /// the first model whose file says where it lies, else as over the middle of the
    /// Netherlands with the north along y.
    pub fn sun_towards(&self) -> Option<Vec3> {
        self.sun.on.then(|| {
            let placed = self.models.iter().find_map(|entry| Some((entry, App::located(entry)?)));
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
