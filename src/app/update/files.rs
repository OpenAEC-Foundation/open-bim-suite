//! Opening, saving and exporting: what the longer messages of [`super::UpdateExt::handle`] do.

use super::*;
use crate::model::Model;
use std::path::PathBuf;

#[easy_ext::ext(FilesExt)]
pub(super) impl App {
    fn on_dropped(&mut self, path: PathBuf) -> Task<Message> {
        // issues and information requirements go to the Validator, beside the models
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        {
            use collab::{Event, File};
            match path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
                Some("bcf" | "bcfzip") => return self.collab_update(Event::Opened(File::Bcf, Some(path))),
                Some("ids") => return self.collab_update(Event::Opened(File::Ids, Some(path))),
                _ => {}
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if project_file::Project::peek(&path).is_some() {
            return self.open(loaders::Source::File(path), false);
        }
        // several files dropped at once come one by one: they follow the one loading
        if matches!(self.status, Status::Loading { .. }) {
            self.add_queue.push(loaders::Source::File(path));
            return Task::none();
        }
        let add = self.model.is_some();
        self.open(loaders::Source::File(path), add)
    }

    fn on_loaded(&mut self, model: Arc<Model>) -> Task<Message> {
        // no room for the scene with this file in it: it is left out, as one that does not
        // read, where the copy would end the program
        if self.adding_model && self.replacing.is_none() {
            if let Some(short) = suite_domain::memory::shortage(self.scene_bytes_with(&model)) {
                let why = loaders::no_room(&model.file_name(), short);
                return self.handle(Message::Loaded(Err(why)));
            }
        }
        let drawings = self.read_drawings(&model);
        let (mut stack, restack) = std::mem::take(&mut self.loading_stack);
        if self.independent_links || !stack.last().is_some_and(loaders::composes) {
            stack.clear();
        }
        let id = model.id;
        self.opened_together.0 += 1;
        // more files wait to be added: this one joins the models, and the scene is built
        // once, after the last
        if self.adding_model && !restack && self.replacing.is_none() && !self.add_queue.is_empty() && self.model.is_some() {
            self.add_model_later(model);
            return Task::batch([drawings, self.open_next(true)]);
        }
        self.scene_stale = false;
        if restack {
            self.replace_last_model(model);
        } else if let Some(i) = self.replacing.take().filter(|_| self.adding_model) {
            self.replace_model(i, model);
        } else if self.adding_model {
            self.add_model(model);
        } else {
            self.set_model(model);
        }
        self.layer_stack = (stack, Some(id));
        self.adding_model = false;
        // the first of several is in: the others are added after it
        if !self.add_queue.is_empty() {
            return Task::batch([drawings, self.open_next(true)]);
        }
        Task::batch([drawings, self.opening_done()])
    }

    fn on_cancel_load(&mut self) -> Task<Message> {
        // an answer that is on its way is not held back: the file is read
        if !matches!(&self.status, Status::Loading { progress, .. } if progress.cancel()) {
            return Task::none();
        }
        let project = self.project_opening.is_some();
        let waiting = std::mem::take(&mut self.add_queue);
        let _ = self.not_opened(loaders::CANCELLED.into());
        self.opened_together.1.extend(waiting.iter().map(|file| (file.name(), loaders::CANCELLED.to_string())));
        self.placing_added.clear();
        self.hiding_added.clear();
        let (opened, left) = (self.opened_together.0, self.opened_together.1.len());
        let task = self.last_answered();
        // (a project says which of its files are not there, as Save may not lose them)
        if opened == 0 || !project {
            let l = crate::app::generated_language();
            self.status = Status::Loaded(if opened == 0 {
                l.text("Openen geannuleerd", "Opening cancelled").into()
            } else {
                l.text("Openen geannuleerd: {count} van de {all} bestanden zijn geopend", "Opening cancelled: {count} of the {all} files are open")
                    .replace("{count}", &opened.to_string()).replace("{all}", &(opened + left).to_string())
            });
        }
        task
    }

    fn on_render_picked(&mut self, mut path: PathBuf) -> Task<Message> {
        let Some(model) = self.model.clone() else { return Task::none() };
        if path.extension().is_none() {
            path.set_extension("png");
        }
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.status = Status::Saving { file, since: Instant::now() };
        // from where the view looks now
        let shot = crate::build_film::Shot { eye: self.camera.eye().to_array(), target: self.camera.target.to_array(), fov: self.camera.fov_y.to_degrees() };
        render_task(model, path, shot)
    }

    fn on_saved(&mut self, result: Result<(PathBuf, f32), String>) -> Task<Message> {
        self.remote_saved(&result);
        if let Ok((path, _)) = &result {
            self.saved_to(path);
        }
        // a file saved into the project folder shows in Docs
        let docs = result.as_ref().map_or_else(|_| Task::none(), |(path, _)| self.docs_saved(path));
        self.status = match result {
            Ok((path, secs)) => {
                let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                Status::Loaded(crate::app::generated_language().text("{file} opgeslagen in {secs} s", "Saved {file} in {secs} s").replace("{file}", &file).replace("{secs}", &crate::app::seconds_text(secs)))
            }
            Err(e) => Status::Error(e),
        };
        docs
    }

    fn on_toggle_flip_up(&mut self) -> Task<Message> {
        self.flip_up = !self.flip_up;
        self.update_explode();
        // the box, the plane and the measurements are in world space: start again
        self.section = None;
        self.plane = None;
        self.measure.reset();
        if self.section_on {
            self.section = self.world_bounds().map(|b| SectionBox::around(&b));
        }
        self.fit();
        Task::none()
    }

    fn on_pick_model(&mut self, i: usize) -> Task<Message> {
        if self.picked_model == Some(i) {
            if !self.closed_models.remove(&i) {
                self.closed_models.insert(i);
            }
        } else if i < self.models.len() {
            self.picked_model = Some(i);
        }
        self.side_tab = SideTab::Properties;
        self.load_map()
    }
}
