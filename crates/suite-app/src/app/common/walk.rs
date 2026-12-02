//! Moving through the model in the 3D view with W, A, S and D, as in a game: forward, to the
//! left, back and to the right, Q and E straight down and up. The camera moves as long as a key
//! is held, smoothly, every frame; with Shift it runs. How W and S go is a setting
//! ([`KeyNavigation`]): flying where the camera looks, up and down with it, or walking level.
//!
//! Outside the Modeller the keys walk whenever the 3D view shows; in the Modeller, whose letters
//! are its tools, while the right button looks around (`shell::Studio`, `Msg::Key`).
use crate::app::{App, Message};
use glam::Vec3;
use web_time::Instant;

/// Walking speed in metres per second, and running with Shift.
pub const WALK: f32 = 3.0;
pub const RUN: f32 = 12.0;
/// A frame that comes late (the window was busy) moves no further than this long a step.
pub const LONGEST_STEP: f32 = 0.1;

/// What W, A, S and D do in the 3D view (a setting kept between sessions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyNavigation {
    /// W and S fly where the camera looks, also up and down; A and D go aside, level.
    #[default]
    Fly,
    /// W and S walk level the way the camera looks, as on a floor.
    Walk,
    /// The letters are only shortcuts.
    Off,
}

/// The keys that walk, held now, and when the camera last moved.
#[derive(Debug, Default, Clone)]
pub struct Walking {
    /// W, S, D, A, E, Q: forward, back, right, left, up, down.
    pub held: [bool; 6],
    pub fast: bool,
    pub last: Option<Instant>,
}

/// The place of a walking key in [`Walking::held`].
pub fn walk_key(c: char) -> Option<usize> {
    "wsdaeq".find(c.to_ascii_lowercase())
}

impl Walking {
    pub fn any(&self) -> bool {
        self.held.iter().any(|&h| h)
    }

    /// (forward, right, up), each −1, 0 or 1.
    pub fn direction(&self) -> (f32, f32, f32) {
        let axis = |plus: usize, minus: usize| self.held[plus] as i8 as f32 - self.held[minus] as i8 as f32;
        (axis(0, 1), axis(2, 3), axis(4, 5))
    }
}

impl App {
    /// The 3D view shows a model to walk through (no sheet, view or drawing over it).
    pub fn can_walk(&self) -> bool {
        self.model.is_some() && self.shown_view().is_none() && self.active_sheet.is_none() && self.active_doc_sheet.is_none()
    }

    /// A walking key is held.
    pub fn is_walking(&self) -> bool {
        self.walking.any()
    }

    /// Looking around with the right button.
    pub fn looking(&self) -> bool {
        self.nav.held.is_some()
    }

    /// A walking key went down or up.
    pub fn walk_key(&mut self, key: char, down: bool, fast: bool) {
        let Some(k) = walk_key(key) else { return };
        if down && (!self.can_walk() || self.key_navigation == KeyNavigation::Off) {
            return;
        }
        let was = self.walking.any();
        self.walking.held[k] = down;
        if down {
            self.walking.fast = fast;
        }
        if down && !was {
            // the first key: the camera moves from this frame on, in perspective as one walks
            self.anim = None;
            self.camera.ortho = false;
            self.walking.last = Some(Instant::now());
        }
        if !self.walking.any() {
            self.walking.last = None;
        }
    }

    /// Every key let go (the window lost the keyboard).
    pub fn walk_stop(&mut self) {
        self.walking = Walking::default();
    }

    /// A frame while keys are held: the camera moves on by the time since the last one.
    pub fn walk_frame(&mut self, now: Instant) {
        let Some(last) = self.walking.last else { return };
        if !self.can_walk() {
            self.walk_stop();
            return;
        }
        let seconds = now.saturating_duration_since(last).as_secs_f32().min(LONGEST_STEP);
        self.walking.last = Some(now);
        let speed = if self.walking.fast { RUN } else { WALK };
        let (forward, right, up) = self.walking.direction();
        self.walk_by(forward, right, up, speed * seconds);
    }

    /// Moves the eye and what it looks at together by `distance`: ahead (`forward`), where the
    /// camera looks when flying and level that way when walking, to its right, or straight up;
    /// the view keeps its direction.
    pub(crate) fn walk_by(&mut self, forward: f32, right: f32, up: f32, distance: f32) {
        let (sin, cos) = self.camera.yaw.sin_cos();
        let ahead = match self.key_navigation {
            KeyNavigation::Fly => self.camera.forward(),
            KeyNavigation::Walk | KeyNavigation::Off => Vec3::new(-cos, -sin, 0.0),
        };
        let aside = Vec3::new(-sin, cos, 0.0);
        let way = ahead * forward + aside * right + Vec3::Z * up;
        if way != Vec3::ZERO {
            self.camera.target += way.normalize() * distance;
        }
    }
}

impl Message {
    /// A walking key from the keyboard, W A S D Q E, pressed or let go.
    pub fn walk(key: char, down: bool, fast: bool) -> Option<Message> {
        walk_key(key).map(|_| Message::WalkKey { key: key.to_ascii_lowercase(), down, fast })
    }
}
