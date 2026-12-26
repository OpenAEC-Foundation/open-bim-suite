//! Data types of the remote product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

pub mod base {
use serde_json::Value;
use std::sync::{mpsc, Arc, Mutex, Weak};

/// Remote control state kept in the app.
#[derive(Debug, Default)]
pub struct RemoteState {
    /// Listen for commands (the window; not the headless paths).
    pub enabled: bool,
    /// `open_file` calls waiting for the model.
    pub pending_load: Vec<RemoteCall>,
    /// `screenshot` calls waiting for the capture.
    pub pending_shots: Vec<RemoteCall>,
    /// `save_file` calls waiting until the file is written.
    pub pending_save: Vec<RemoteCall>,
    /// Size of the last viewport screenshot handed out: screen coordinates in commands are in its
    /// pixels.
    pub shot_image: Option<(u32, u32)>,
    /// The modelling command under way is one of a row: its work may be shown with that of the
    /// next ones.
    pub shows_later: bool,
    /// Work of modelling commands is in the model and not shown yet: since when, and when the
    /// last of it came.
    pub unshown: Option<(web_time::Instant, web_time::Instant)>,
    /// How often the modelled project was shown anew (the slow part of a change).
    pub shown_anew: usize,
    /// What was found among the elements, for the next page of it.
    pub found: Mutex<Found>,
}

/// What was found among the elements of a model and where each of them is drawn, kept while a
/// client reads it page by page: a page then costs what it holds, not the whole model again.
#[derive(Debug, Default)]
pub struct Found {
    /// The model it was found in. A change of the model makes it another one: nothing here is
    /// held on to then.
    pub model: Weak<crate::model::Model>,
    /// Per question what fits it, in the order it is given; the last asked last.
    pub lists: Vec<(Asked, Arc<Vec<(u64, Listed)>>)>,
    pub ranges: Option<Arc<Ranges>>,
    /// How many elements were looked at for all of it so far (for the test).
    pub looked_at: usize,
}

/// Where every element is drawn: per layer the first of its indices and how many there are.
pub type Ranges = std::collections::HashMap<u64, Vec<(usize, u32, u32)>>;

/// What is asked of the elements.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub text: String,
    pub layer: String,
    pub conditions: Vec<(String, String)>,
    /// Only what is in sight: the layers and the analysis models that are switched on.
    pub sight: Option<(Vec<bool>, Vec<bool>)>,
}

/// Where a match is listed: the first layer of its triangles, or the structural part it is in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Listed {
    Layer(u32),
    Structural(u32),
}

/// A command from a client and the way back for its answer.
#[derive(Clone)]
pub struct RemoteCall {
    pub cmd: String,
    pub args: Value,
    reply: Arc<Mutex<Option<mpsc::Sender<Answer>>>>,
}

impl RemoteCall {
    pub fn new(cmd: &str, mut args: Value) -> (Self, mpsc::Receiver<Answer>) {
        let (tx, rx) = mpsc::channel();
        // a picture of the project is one of the window without what stands round the project
        let cmd = if cmd == "preview" {
            if !args.is_object() {
                args = serde_json::json!({});
            }
            args["area"] = "viewport".into();
            "screenshot"
        } else {
            cmd
        };
        (Self { cmd: cmd.to_string(), args, reply: Arc::new(Mutex::new(Some(tx))) }, rx)
    }

    /// Answers once; later answers are dropped.
    pub fn answer(&self, answer: Answer) {
        if let Some(tx) = self.reply.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(answer);
        }
    }
}

impl std::fmt::Debug for RemoteCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RemoteCall({} {})", self.cmd, self.args)
    }
}

pub type Answer = Result<Value, String>;
}
