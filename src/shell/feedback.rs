use super::*;

/// The feedback form: what is written in it, and how sending it goes.
#[derive(Default)]
pub struct Feedback {
    pub(super) email: String,
    pub(super) name: String,
    /// What it is about (an index into [`FEEDBACK_KINDS`]).
    pub(super) kind: usize,
    pub(super) message: iced::widget::text_editor::Content,
    /// How the writer feels (an index into [`FEEDBACK_MOODS`]), if said.
    pub(super) mood: Option<usize>,
    /// The window it is written in, asked when the form opens.
    pub(super) screen: Option<Screen>,
    /// The writer keeps the computer and the window to themselves.
    pub(super) without_system: bool,
    pub(super) state: FeedbackState,
}

/// The window as the system has it: a click that lands beside its button hangs on these.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// The scale of the display, apart from the size of the interface.
    pub(super) scale: f32,
    /// The size of the window in the units of the interface.
    pub(super) size: iced::Size,
    pub(super) maximized: bool,
}

impl Screen {
    pub(super) fn ask(id: iced::window::Id) -> Task<Screen> {
        use iced::window;
        window::scale_factor(id).then(move |scale| window::size(id).then(move |size| window::is_maximized(id).map(move |maximized| Screen { scale, size, maximized })))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) enum FeedbackState {
    #[default]
    Writing,
    Sending,
    Sent,
    Failed(String),
}

/// A step in the feedback form.
#[derive(Debug, Clone)]
pub enum FeedbackMsg {
    Email(String),
    Name(String),
    Kind(usize),
    Message(iced::widget::text_editor::Action),
    Mood(usize),
    /// What the window is like, as the system answers.
    Screen(Screen),
    /// Send the computer and the window along, or not.
    System(bool),
    Send,
    Done(Result<(), String>),
    Again,
}

/// What feedback can be about, as the feedback service names it, with its label.
pub(super) const FEEDBACK_KINDS: [(&str, &str, &str); 3] = [("general", "Algemeen", "General"), ("bug", "Fout", "Bug"), ("feature", "Wens", "Feature")];
/// How the writer feels, as the feedback service names it, with its label.
pub(super) const FEEDBACK_MOODS: [(&str, &str, &str); 3] = [("Frustrated", "Gefrustreerd", "Frustrated"), ("Neutral", "Neutraal", "Neutral"), ("Happy", "Blij", "Happy")];
/// Where feedback on the OpenAEC apps goes, and what this app is called there.
#[cfg(not(target_arch = "wasm32"))]
const FEEDBACK_URL: &str = "https://open-feedback-studio.pages.dev/api/feedback";
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const FEEDBACK_APP: &str = "open-3d-viewer";
/// The shortest and the longest message the service takes.
const FEEDBACK_SHORTEST: usize = 10;
pub(super) const FEEDBACK_LONGEST: usize = 5000;

impl Feedback {
    pub(super) fn wording(&self) -> String {
        self.message.text().trim().to_string()
    }

    /// An e-mail address is asked, to answer the writer.
    pub(super) fn email_ok(&self) -> bool {
        let e = self.email.trim();
        !e.contains(char::is_whitespace) && e.split_once('@').is_some_and(|(name, host)| !name.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.'))
    }

    /// The computer and the window in one line, for whoever reads the message: in English, and
    /// nothing in it says whose computer it is. `interface` is the size of the interface chosen.
    pub(super) fn system(&self, interface: f64) -> String {
        let mut parts = vec![format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)];
        // on Linux the kind of session decides how a window is placed and scaled
        #[cfg(target_os = "linux")]
        parts.extend(["XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP"].iter().filter_map(|name| std::env::var(name).ok()).filter(|v| !v.is_empty()));
        if let Some(s) = self.screen {
            parts.push(format!("display {:.0}%", s.scale * 100.0));
            parts.push(format!("window {:.0} x {:.0}{}", s.size.width, s.size.height, if s.maximized { ", maximised" } else { "" }));
        }
        parts.push(format!("interface {:.0}%", interface * 100.0));
        parts.join(" | ")
    }

    /// The message as it is sent: with the line on the computer under it, if the writer leaves it on.
    pub(super) fn sent(&self, interface: f64) -> String {
        let wording = self.wording();
        if self.without_system { wording } else { format!("{wording}\n\n{}", self.system(interface)) }
    }

    pub(super) fn ready(&self, interface: f64) -> bool {
        self.email_ok() && self.wording().chars().count() >= FEEDBACK_SHORTEST && self.sent(interface).chars().count() <= FEEDBACK_LONGEST && self.state != FeedbackState::Sending
    }

    /// What is sent: only what the writer filled in, the version of the app and, unless the writer
    /// takes it off, the line on the computer the form shows.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(super) fn payload(&self, interface: f64) -> serde_json::Value {
        let mut out = serde_json::json!({
            "app": FEEDBACK_APP,
            "email": self.email.trim(),
            "category": FEEDBACK_KINDS[self.kind.min(2)].0,
            "message": self.sent(interface),
            "appVersion": env!("O3V_BUILD_VERSION"),
        });
        if !self.name.trim().is_empty() {
            out["fullname"] = self.name.trim().into();
        }
        if let Some(mood) = self.mood.and_then(|m| FEEDBACK_MOODS.get(m)) {
            out["sentiment"] = mood.0.into();
        }
        out
    }
}

/// Sends feedback to the service; what went wrong as the service says it, else the status.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn send_feedback(payload: serde_json::Value) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(20)).user_agent(concat!("OpenBIMSuite/", env!("O3V_BUILD_VERSION"))).build();
    match agent.post(FEEDBACK_URL).set("Content-Type", "application/json").send_string(&payload.to_string()) {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, response)) => {
            let said = response.into_string().ok().and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok()).and_then(|v| v.get("error")?.as_str().map(str::to_string));
            Err(said.unwrap_or_else(|| format!("HTTP {code}")))
        }
        Err(e) => Err(e.to_string()),
    }
}
