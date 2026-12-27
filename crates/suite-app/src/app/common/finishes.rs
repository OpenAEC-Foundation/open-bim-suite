//! What the surfaces of the model shown are made of, for the rendered view
//! (`suite_domain::finish`). Found when that view is first asked for, and again for what a change
//! made anew; every other view does without.

use crate::app::App;
use crate::viewport::render::RenderMode;
use std::sync::Arc;

impl App {
    /// Another way to draw the model.
    pub fn set_mode(&mut self, mode: RenderMode) {
        self.mode = mode;
        self.refresh_finishes();
    }

    /// Finds the finishes of the model shown, where the view shows them. A layer that is still the
    /// same keeps what was found of it.
    pub fn refresh_finishes(&mut self) {
        if self.mode != RenderMode::Rendered {
            return;
        }
        let Some(model) = self.model.clone() else {
            self.finishes = Default::default();
            self.finished.clear();
            return;
        };
        let before = std::mem::take(&mut self.finished);
        for (l, layer) in model.layers.shared().enumerate() {
            let weak = Arc::downgrade(layer);
            let same = before.iter().find(|(old, _)| old.ptr_eq(&weak)).map(|(_, found)| found.clone());
            let found = same.unwrap_or_else(|| suite_domain::finish::finishes(&model, l).map(Arc::new));
            self.finished.push((weak, found));
        }
        self.finishes = Arc::new(self.finished.iter().map(|(_, found)| found.clone()).collect());
    }
}
