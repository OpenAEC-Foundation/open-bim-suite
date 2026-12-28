//! The second window: a part of the Validator's panel in a window of its own, for a second screen.
//! It is a view on the same state as the main window, so a selection made in one is there in the
//! other. The desktop app alone can open it; the first window opened is always the main one.

use super::*;
use iced::window::{Event as Said, Id};

/// How small the second window can be made, and how large it opens the first time.
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
const LEAST: iced::Size = iced::Size::new(360.0, 300.0);
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
const FIRST: [f32; 2] = [560.0, 800.0];

/// The least of a window's title bar that has to lie on a screen to take hold of it.
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
const HOLD: f32 = 80.0;

/// Whether a window at `at` (left, top, width, height) can be taken hold of on `screens`, the
/// rectangle around all screens: the one it was on last time may be gone.
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
fn within_reach(at: [f32; 4], screens: [f32; 4]) -> bool {
    let [x, y, w, _] = at;
    let [left, top, width, height] = screens;
    x + w >= left + HOLD && x <= left + width - HOLD && y >= top - 10.0 && y <= top + height - HOLD
}

/// The rectangle around all screens, as windows count their place; none where the system does not
/// say, or sees to it itself.
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
fn screens() -> Option<[f32; 4]> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::HiDpi::GetDpiForSystem;
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};
        // SAFETY: these only ask the system for numbers
        let (dpi, at) = unsafe { (GetDpiForSystem(), [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|k| GetSystemMetrics(k))) };
        let scale = (dpi as f32 / 96.0).max(1.0);
        Some(at.map(|v| v as f32 / scale)).filter(|at| at[2] > 0.0 && at[3] > 0.0)
    }
    #[cfg(not(windows))]
    None
}

/// What a window tells of itself that the shell keeps.
pub(super) fn said(event: iced::Event, _: iced::event::Status, id: Id) -> Option<Msg> {
    match event {
        iced::Event::Window(said @ (Said::Opened { .. } | Said::Moved(_) | Said::Resized(_) | Said::CloseRequested)) => Some(Msg::Window(id, said)),
        _ => None,
    }
}

impl Studio {
    /// A window opened, moved, changed size or was asked to close.
    pub(super) fn window_said(&mut self, id: Id, said: Said) -> Task<Msg> {
        if self.apart_window == Some(id) {
            return self.apart_said(said);
        }
        // the first is the main one; what one that has just closed still says is of no account
        if *self.main_window.get_or_insert(id) != id {
            return Task::none();
        }
        match said {
            Said::Opened { position, size } => {
                if let Some(at) = position {
                    self.main_moved(at);
                }
                Task::batch([self.update(Msg::Sized(size)), self.update(Msg::WindowOpened(id))])
            }
            Said::Moved(at) => {
                self.main_moved(at);
                Task::none()
            }
            Said::Resized(size) => self.update(Msg::Sized(size)),
            Said::CloseRequested => self.update(Msg::CloseWindow),
            _ => Task::none(),
        }
    }

    fn main_moved(&mut self, at: Point) {
        // (folded to the taskbar it says it is far off every screen)
        if at.x > -30_000.0 {
            self.main_at = at;
        }
    }

    fn apart_said(&mut self, said: Said) -> Task<Msg> {
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        {
            let two = |s: iced::Size| Some([s.width, s.height]);
            match said {
                Said::Opened { position, size } => self.app.collab.apart_moved(position.map(|p| [p.x, p.y]), two(size)),
                Said::Moved(at) => self.app.collab.apart_moved(Some([at.x, at.y]), None),
                Said::Resized(size) => self.app.collab.apart_moved(None, two(size)),
                // closed by its own cross: the part is the panel's again
                Said::CloseRequested => return self.update(Msg::App(Message::Collab(crate::app::collab::Event::Apart(None)))),
                _ => {}
            }
        }
        let _ = said;
        Task::none()
    }

    /// Tells the Validator's panel which windows there are, before it lays out its parts.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub(super) fn tell_windows(&mut self) {
        self.app.collab.windows = self.windows;
        self.app.collab.window = [self.main_at.x, self.main_at.y, self.width, self.height];
    }

    /// Keeps where the second window stood, as the app closes: it says so at every step of a drag.
    pub(super) fn keep_windows(&mut self) {
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        self.app.collab.keep_layout();
    }

    /// Opens the second window when a part asks for one while the Validator shows, and closes it
    /// when none does. In another product it stays: that is what a second screen is for.
    pub(super) fn apart_follow(&mut self) -> Task<Msg> {
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        match (self.app.collab.apart_shown(), self.apart_window) {
            (Some(_), None) if self.window_open && self.product() == Product::Validator => {
                let (id, opened) = iced::window::open(self.apart_settings(screens()));
                self.apart_window = Some(id);
                return opened.then(|_| Task::none());
            }
            (None, Some(id)) => {
                self.apart_window = None;
                return iced::window::close(id);
            }
            _ => {}
        }
        Task::none()
    }

    /// The second window as it opens: where it was last, unless that screen is no longer there.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    fn apart_settings(&self, screens: Option<[f32; 4]>) -> iced::window::Settings {
        // the interface has a scale of its own, the system's windows have not
        let scale = self.prefs.scale() as f32;
        let at = self.app.collab.apart_at.map(|at| at.map(|v| v * scale));
        let [width, height] = at.map_or(FIRST, |at| [at[2], at[3]]);
        let there = at.filter(|at| screens.is_none_or(|s| within_reach(*at, s)));
        iced::window::Settings {
            size: iced::Size::new(width.max(LEAST.width), height.max(LEAST.height)),
            min_size: Some(LEAST),
            position: there.map_or(iced::window::Position::Default, |at| iced::window::Position::Specific(Point::new(at[0], at[1]))),
            visible: std::env::var_os("O3V_MCP_BACKGROUND").is_none(),
            exit_on_close_request: false,
            icon: self.window_icon.clone(),
            ..Default::default()
        }
    }

    /// The view of window `id`.
    pub fn view_in(&self, id: Id) -> Element<'_, Msg> {
        if self.apart_window != Some(id) {
            return self.view();
        }
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        {
            crate::app::set_ui_language(self.l());
            let look = self.look();
            let c = look.color;
            let part = self.app.collab_apart(look, self.l()).unwrap_or_else(|| Space::new().into());
            let part = container(Self::pane(part)).style(move |_| container::Style { background: Some(c.panel.into()), ..Default::default() });
            // a dialog of the main window is answered first
            return focus::inert(part, self.dialog.is_some());
        }
        #[cfg(not(all(feature = "validator", not(target_arch = "wasm32"))))]
        Space::new().into()
    }

    pub fn title_in(&self, id: Id) -> String {
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        if self.apart_window == Some(id) {
            if let Some(part) = self.app.collab_apart_name(self.l()) {
                return format!("{part} · {}", self.title());
            }
        }
        let _ = id;
        self.title()
    }
}

#[cfg(all(test, feature = "validator"))]
mod tests {
    use super::*;
    use crate::app::collab::Event;
    use crate::app::kinds::validator::layout::Place;
    use crate::app::kinds::validator::state::Tab;

    fn collab(event: Event) -> Msg {
        Msg::App(Message::Collab(event))
    }

    /// The Validator with a model in its main window, which stands at (100, 50) on the screens.
    fn two_windows() -> (Studio, Id) {
        let mut studio = Studio::new(App::default());
        studio.prefs.language = Language::English;
        studio.windows = true;
        studio.app.set_model(std::sync::Arc::new(crate::app::product_tests::validator::panel::two_blocks()));
        let main = Id::unique();
        let _ = studio.update(Msg::Window(main, Said::Opened { position: Some(Point::new(100.0, 50.0)), size: iced::Size::new(1600.0, 1000.0) }));
        let _ = studio.update(Msg::Product(Product::Validator));
        (studio, main)
    }

    fn finds(studio: &Studio, id: Id, wording: &str) -> bool {
        iced_test::simulator(studio.view_in(id)).find(wording).is_ok()
    }

    #[test]
    fn a_part_dragged_off_the_window_gets_one_of_its_own_and_comes_back() {
        let (mut studio, main) = two_windows();
        assert_eq!((studio.width, studio.height, studio.apart_window), (1600.0, 1000.0, None));
        // let go to the right of the main window: on the second screen
        let _ = studio.update(collab(Event::PartDropped(Place::Panel, Tab::Clashes, [1900.0, 200.0])));
        let apart = studio.apart_window.expect("a second window");
        assert_eq!((studio.app.collab.tab, studio.app.collab.apart), (Tab::Checks, Some(Tab::Clashes)));
        let at = studio.app.collab.apart_at.unwrap();
        assert!(at[0] > 1700.0 && at[0] < 2000.0 && at[1] > 200.0 && at[1] < 260.0, "under the pointer: {at:?}");
        // it shows the clashes, the panel of the main window the checks (the ribbon over it has the
        // buttons of both), and each says what it is
        let panel = |wording: &str| crate::app::test_ui_of(iced::Size::new(400.0, 1600.0), studio.app.collab_body(studio.look(), Language::English)).find(wording).is_ok();
        assert!(finds(&studio, apart, "Find clashes"), "the second window has the clashes");
        assert!(panel("Check model"), "the panel has the checks");
        assert!(!panel("Find clashes"), "the panel has the clashes too");
        assert!(studio.title_in(apart).starts_with("Clashes · ") && studio.title_in(main) == studio.title());
        // what it says of itself is its own: the main window keeps its size
        let _ = studio.update(Msg::Window(apart, Said::Opened { position: Some(Point::new(1960.0, 230.0)), size: iced::Size::new(560.0, 800.0) }));
        let _ = studio.update(Msg::Window(apart, Said::Resized(iced::Size::new(700.0, 900.0))));
        let _ = studio.update(Msg::Window(apart, Said::Moved(Point::new(2000.0, 240.0))));
        let _ = studio.update(Msg::Window(apart, Said::Moved(Point::new(-32000.0, -32000.0))));
        assert_eq!((studio.app.collab.apart_at, studio.width), (Some([2000.0, 240.0, 700.0, 900.0]), 1600.0));
        // a run that finds clashes leaves the panel on the checks: they show already
        let _ = studio.update(collab(Event::Clash));
        let run = studio.app.collab.run;
        let _ = studio.update(collab(Event::Clashed(run, Vec::new())));
        assert_eq!(studio.app.collab.tab, Tab::Checks);
        // in another product it stays
        let _ = studio.update(Msg::Product(Product::Modeller));
        assert_eq!(studio.apart_window, Some(apart));
        let _ = studio.update(Msg::Product(Product::Validator));
        // dragged by its head over the right half of the main window it is beside the panel
        let _ = studio.update(collab(Event::PartDropped(Place::Apart, Tab::Clashes, [-500.0, 100.0])));
        assert_eq!((studio.app.collab.beside, studio.app.collab.apart, studio.apart_window), (Some(Tab::Clashes), None, None));
        // the last a closed window says changes nothing
        let _ = studio.update(Msg::Window(apart, Said::Resized(iced::Size::new(10.0, 10.0))));
        assert_eq!(studio.width, 1600.0);
        // and closed by its own cross the part is the panel's again
        let _ = studio.update(collab(Event::Apart(Some(Tab::Checks))));
        let apart = studio.apart_window.expect("a second window");
        assert_eq!((studio.app.collab.tab, studio.app.collab.beside), (Tab::Compare, Some(Tab::Clashes)));
        let _ = studio.update(Msg::Window(apart, Said::CloseRequested));
        assert_eq!((studio.app.collab.apart, studio.apart_window), (None, None));
        let _ = studio.update(collab(Event::Tab(Tab::Checks)));
        assert_eq!(studio.app.collab.tab, Tab::Checks);
    }

    #[test]
    fn the_second_window_opens_where_it_was_unless_that_screen_is_gone() {
        let (mut studio, _) = two_windows();
        studio.app.collab.apart_at = Some([2500.0, 100.0, 600.0, 700.0]);
        let place = |studio: &Studio, screens| match studio.apart_settings(screens).position {
            iced::window::Position::Specific(at) => Some((at.x, at.y)),
            _ => None,
        };
        let scale = studio.prefs.scale() as f32;
        assert_eq!(place(&studio, Some([0.0, 0.0, 3840.0, 1080.0])), Some((2500.0 * scale, 100.0 * scale)));
        assert_eq!(place(&studio, None), Some((2500.0 * scale, 100.0 * scale)));
        assert_eq!(place(&studio, Some([0.0, 0.0, 1920.0, 1080.0])), None);
        // a screen to the left of the first
        studio.app.collab.apart_at = Some([-1500.0, 100.0, 600.0, 700.0]);
        assert!(place(&studio, Some([-1920.0, 0.0, 3840.0, 1080.0])).is_some() && place(&studio, Some([0.0, 0.0, 1920.0, 1080.0])).is_none());
    }

    #[test]
    fn without_a_second_window_a_part_goes_beside_the_panel() {
        // the program behind the web page has one window only
        let (mut studio, _) = two_windows();
        studio.windows = false;
        let _ = studio.update(collab(Event::PartDropped(Place::Panel, Tab::Clashes, [1900.0, 200.0])));
        assert_eq!((studio.app.collab.beside, studio.app.collab.apart, studio.apart_window), (Some(Tab::Clashes), None, None));
    }
}
