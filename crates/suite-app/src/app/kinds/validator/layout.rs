//! How the Validator's panel is laid out: the part it shows, the part beside it in the right pane,
//! and the heights dragged. Kept between sessions.

use crate::app::kinds::validator::collab::State;
use crate::app::kinds::validator::state::Tab;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The parts of the Validator's own panel, in the order of its bar.
pub const PARTS: [Tab; 5] = [Tab::Checks, Tab::Clashes, Tab::Compare, Tab::Colours, Tab::Classes];

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub tab: Tab,
    pub beside: Option<Tab>,
    /// How high the part beside was dragged; none: half the window.
    pub beside_height: Option<f32>,
    /// How high the list of models was dragged; none: as many rows as it needs.
    pub models_height: Option<f32>,
}

impl Layout {
    /// The layout kept in `path`; the usual one when there is none, or none that can be read.
    pub fn load(path: &Path) -> Layout {
        std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}

/// Where the Validator keeps the layout of its panel: beside the preferences.
pub fn layout_file() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person set on this machine
    if crate::testing::active() {
        return None;
    }
    Some(crate::ui::host_io::settings_dir()?.join("validator-layout.json"))
}

impl State {
    /// The layout as it is now. (The Collaborator and Take-off show parts of their own over the
    /// same state: those are not where the Validator opens on.)
    pub fn layout(&self) -> Layout {
        Layout {
            tab: if PARTS.contains(&self.tab) { self.tab } else { self.layout_kept.tab },
            beside: self.beside,
            beside_height: self.beside_height,
            models_height: self.models_height,
        }
    }

    /// Lays the panel out as `kept` has it.
    pub fn lay_out(&mut self, kept: Layout) {
        let height = |h: Option<f32>| h.filter(|h| h.is_finite() && *h > 0.0);
        self.layout_kept = kept;
        self.tab = kept.tab;
        self.beside = kept.beside.filter(|t| *t != kept.tab);
        self.beside_height = height(kept.beside_height);
        self.models_height = height(kept.models_height);
    }

    /// Writes the layout when it is another than was kept.
    pub fn keep_layout(&mut self) {
        let now = self.layout();
        if now != self.layout_kept {
            self.layout_kept = now;
            if let Some(Err(e)) = self.layout_path.as_deref().map(|path| now.save(path)) {
                eprintln!("layout: {e}");
            }
        }
    }
}
