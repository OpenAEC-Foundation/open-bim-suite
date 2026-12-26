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
    pub(super) state: FeedbackState,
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

    pub(super) fn ready(&self) -> bool {
        let n = self.wording().chars().count();
        self.email_ok() && (FEEDBACK_SHORTEST..=FEEDBACK_LONGEST).contains(&n) && self.state != FeedbackState::Sending
    }

    /// What is sent: only what the writer filled in, and the version of the app.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(super) fn payload(&self) -> serde_json::Value {
        let mut out = serde_json::json!({
            "app": FEEDBACK_APP,
            "email": self.email.trim(),
            "category": FEEDBACK_KINDS[self.kind.min(2)].0,
            "message": self.wording(),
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
