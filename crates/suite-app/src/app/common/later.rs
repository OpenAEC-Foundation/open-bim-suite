//! The drawings a loader leaves for after the model shows (see [`crate::model::Later`]): on a
//! large Revit project the annotated views, legends and sheets take far longer to read than the
//! model itself. They are read on a worker thread while the model is on screen, and put into the
//! model when they are in: the views opened meanwhile get their annotations then.

use crate::app::{App, Message};
use crate::model::{Drawings, Model};
use iced::Task;
use std::sync::Arc;

/// Runs the work on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn later_task(id: u64, work: Box<dyn FnOnce() -> Drawings + Send>) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(work());
            });
            rx.await.unwrap_or_default()
        },
        move |drawings| Message::Drawings(id, Box::new(drawings)),
    )
}

/// The browser has no threads: the drawings are read in the task.
#[cfg(target_arch = "wasm32")]
pub(crate) fn later_task(id: u64, work: Box<dyn FnOnce() -> Drawings + Send>) -> Task<Message> {
    Task::perform(async move { work() }, move |drawings| Message::Drawings(id, Box::new(drawings)))
}

impl App {
    /// Starts reading the drawings the loader of `model` left for after the model shows.
    pub fn read_drawings(&mut self, model: &Model) -> Task<Message> {
        let Some(work) = model.project.later.take() else { return Task::none() };
        self.drawings_pending.insert(model.id);
        later_task(model.id, work)
    }

    /// True while the drawings of a model are being read.
    pub fn reads_drawings(&self, model: &Model) -> bool {
        self.drawings_pending.contains(&model.id)
    }

    /// The file the scene of the open models goes by, and its format: the project they are, or
    /// the one file that is open while nothing is modelled beside it (what was, was taken back).
    /// None for several files: the scene then says how many.
    pub fn scene_named(&self) -> Option<(std::path::PathBuf, String)> {
        if let Some(path) = &self.modeller.project_file {
            return Some((path.clone(), "IFCX".into()));
        }
        let mut files = self.models.iter().map(|entry| &entry.model).filter(|m| Some(m.id) != self.modeller.shown);
        match (files.next(), files.next()) {
            (Some(one), None) if self.modeller.model.is_empty() => Some((one.path.clone(), one.format.clone())),
            _ => None,
        }
    }

    /// Puts the drawings that were read into their model (by its id) and shows it again as it
    /// was shown: the camera, the selection and the open tabs stay.
    pub fn take_drawings(&mut self, id: u64, drawings: Drawings) -> Task<Message> {
        if !self.drawings_pending.remove(&id) {
            return Task::none();
        }
        let before = self.before_drawings();
        let with = |model: &Model| {
            let mut model = model.clone();
            model.project.take_over(drawings.clone());
            Arc::new(model)
        };
        let owner = self.modeller.imported_owner.filter(|(before,_)| *before == id).map_or(id, |(_,after)| after);
        let owner = if let Some((original, now)) = self.modeller.files.get_mut(&owner) {
            *original = with(original);
            *now
        } else { owner };
        let scene = match self.models.iter().position(|entry| entry.model.id == owner) {
            Some(k) => {
                self.models[k].model = with(&self.models[k].model);
                let sources: Vec<Arc<Model>> = self.models.iter().map(|entry| entry.model.clone()).collect();
                let moves: Vec<glam::DVec3> = self.models.iter().map(|entry| entry.placed.moved).collect();
                let turns: Vec<f64> = self.models.iter().map(|entry| entry.placed.turned).collect();
                match sources.as_slice() {
                    [one] if moves[0] == glam::DVec3::ZERO && turns[0] == 0.0 => one.clone(),
                    _ => {
                        // the same scene as before: it keeps its id, so nothing is uploaded again
                        let mut scene = self.compose_files(&sources, &moves, &turns);
                        scene.id = self.model.as_ref().map_or(scene.id, |shown| shown.id);
                        if let Some(named) = self.scene_named() {
                            (scene.path, scene.format) = named;
                        }
                        Arc::new(scene)
                    }
                }
            }
            // a model shown without an entry of its own
            None => match self.model.as_ref().filter(|m| m.id == id) {
                Some(shown) => with(shown),
                None => return Task::none(),
            },
        };
        // the drawings the document draws, and the cuts made without the joins and phases
        self.document.recognise(&scene);
        self.cuts.clear();
        self.cut_epoch += 1;
        self.model = Some(scene);
        // what the plans hold of the model: the symbols in their linework are those of its piles
        self.tag_plans();
        self.settle_drawings(before);
        // a sheet opened meanwhile showed the frames of its views alone: drawn again, with them
        let shown = match self.active_sheet {
            Some(i) => self.open_sheet(i),
            None => Task::none(),
        };
        // and the views of every drawing are cut ahead, so a drawing opens at once
        Task::batch([shown, self.cut_ahead()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Later, Layer, Sheet};

    fn model(name: &str) -> Model {
        let layer = Layer { name: "Walls".into(), positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0], indices: vec![0, 1, 2], elements: vec![(1, 0, 3)], ..Default::default() };
        let mut model = Model::new(std::path::PathBuf::from(name), "Revit", vec![layer]);
        model.project.later = Later::new(|| Drawings { sheets: vec![Sheet::new("A1".into(), "Plan".into(), None, Vec::new())], ..Default::default() });
        model
    }

    /// A file read at once (without a window) has its drawings.
    #[test]
    fn a_model_completed_has_its_drawings() {
        let mut model = model("a.rvt");
        model.complete();
        assert_eq!(model.project.sheets.len(), 1);
    }
}
