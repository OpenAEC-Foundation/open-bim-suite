//! A part of a large file to look at while the rest of it is read. It is drawn and looked around
//! in; nothing of it can be picked, and the model itself takes its place.

use super::*;

/// The part shown now.
pub struct Preview {
    pub model: Arc<Model>,
    pub visible: Vec<bool>,
    /// The view as it was last fitted to a part. The one who looks around has another, and keeps
    /// it.
    pub fitted: Camera,
}

impl App {
    /// The part to draw: only while a file is read, and in the place of nothing.
    pub fn preview_shown(&self) -> Option<&Preview> {
        self.preview.as_ref().filter(|_| self.model.is_none() && matches!(self.status, Status::Loading { .. }))
    }

    /// Takes the newest part the reader has left, if any.
    pub fn take_preview(&mut self) {
        let Status::Loading { progress, .. } = &self.status else { return };
        let Some(model) = progress.take_preview().filter(|_| self.model.is_none()) else { return };
        if self.preview.is_none() {
            self.camera.set_preset(self.initial_view.unwrap_or(ViewPreset::Iso));
        }
        let follows = self.preview.as_ref().is_none_or(|p| p.fitted == self.camera);
        let fitted = self.preview.as_ref().map_or(self.camera, |p| p.fitted);
        self.preview = Some(Preview { visible: vec![true; model.layers.len()], model, fitted });
        if follows {
            self.fit();
            let now = self.camera;
            if let Some(preview) = &mut self.preview {
                preview.fitted = now;
            }
        }
    }

    /// Fits the view to the model that has come in: from where the one who looked around in the
    /// part shown before left it, else from the view a file opens in.
    pub fn first_view(&mut self) {
        let opens = self.initial_view.take().unwrap_or(ViewPreset::Iso);
        if self.preview.take().is_some_and(|p| p.fitted != self.camera) {
            self.anim = None;
            return self.keep_reach();
        }
        self.camera.set_preset(opens);
        self.fit();
    }
}
