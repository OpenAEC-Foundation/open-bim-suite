//! The frame of the window: what the longer messages of [`Studio::update`] do.

use super::*;

impl Studio {
    pub(super) fn on_title_press(&mut self) -> Task<Msg> {
        let now = Instant::now();
        let double = self.last_title_press.is_some_and(|t| now.duration_since(t) < Duration::from_millis(400));
        self.last_title_press = Some(now);
        if double {
            self.last_title_press = None;
            return self.update(Msg::Maximize);
        }
        #[cfg(windows)]
        if let Some(maximized) = self.native_window.and_then(crate::dpi_drag::drag_caption) {
            self.maximized = maximized;
            return Task::none();
        }
        iced::window::oldest().and_then(iced::window::drag)
    }

    /// the viewer changes no files, so closing needs no questions
    pub(super) fn on_close_window(&mut self) -> Task<Msg> {
        // work not saved is asked about first
        if !self.unsaved_projects().is_empty() {
            self.dialog = Some(Dialog::Unsaved(None));
            self.backstage = false;
            return Task::none();
        }
        self.keep_windows();
        #[cfg(not(target_arch = "wasm32"))]
        self.clear_recovery();
        iced::exit()
    }

    pub(super) fn on_feedback(&mut self, step: FeedbackMsg) -> Task<Msg> {
        let interface = self.prefs.scale();
        let form = &mut self.feedback;
        match step {
            FeedbackMsg::Email(e) => form.email = e,
            FeedbackMsg::Name(n) => form.name = n,
            FeedbackMsg::Kind(k) => form.kind = k,
            FeedbackMsg::Message(action) => form.message.perform(action),
            FeedbackMsg::Mood(m) => form.mood = if form.mood == Some(m) { None } else { Some(m) },
            FeedbackMsg::Screen(screen) => form.screen = Some(screen),
            FeedbackMsg::System(along) => form.without_system = !along,
            // another one: who writes stays filled in
            FeedbackMsg::Again => *form = Feedback { email: std::mem::take(&mut form.email), name: std::mem::take(&mut form.name), screen: form.screen, without_system: form.without_system, ..Feedback::default() },
            FeedbackMsg::Done(result) => {
                form.state = match result {
                    Ok(()) => FeedbackState::Sent,
                    Err(e) => FeedbackState::Failed(e),
                }
            }
            FeedbackMsg::Send if form.ready(interface) => {
                form.state = FeedbackState::Sending;
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let payload = form.payload(interface);
                    let (tx, rx) = iced::futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(send_feedback(payload));
                    });
                    return Task::perform(async move { rx.await.unwrap_or_else(|_| Err("not sent".to_string())) }, |r| Msg::Feedback(FeedbackMsg::Done(r)));
                }
            }
            FeedbackMsg::Send => {}
        }
        Task::none()
    }

    pub(super) fn on_planner_reload(&mut self) -> Task<Msg> {
        // a frame that could not be made is tried again: `update_with_frame` lays it
        if self.planner_failed.take().is_some() {
            self.planner_shown = None;
            self.app.status = Status::Ready;
            return Task::none();
        }
        #[cfg(all(feature = "planner", windows))]
        let task = iced::window::oldest().and_then(|id| iced::window::run(id, |_| crate::planner_frame::reload())).map(Msg::PlannerDone);
        #[cfg(not(all(feature = "planner", windows)))]
        let task = Task::none();
        task
    }

    pub(super) fn on_page_asked(&mut self, asked: String) -> Task<Msg> {
        // a page of the house asks for another tool: beside it, or in its place
        let asked: serde_json::Value = serde_json::from_str(&asked).unwrap_or_default();
        if asked["o3v"] == "tool" {
            if let Some(tool) = asked["tool"].as_str().and_then(Product::parse).filter(|p| self.products.contains(p) && Self::url_of(*p).is_some()) {
                let beside = asked["beside"].as_bool().unwrap_or(false) && tool != self.product();
                return self.update(if beside { Msg::Beside(Some(tool)) } else { Msg::Product(tool) });
            }
        }
        Task::none()
    }
}
