//! The modelled elements out to CAD: one STEP AP214 file of their exact solids
//! ([`bim_core::exact`]), each element a product of its own, round members and bowed slab edges
//! as true cylinders and arcs. And the analysis model of its structural members as `sam-json`
//! (see [`crate::structural::of_modelled`]).

use crate::app::{App, Message, Status};
use iced::Task;
use std::path::PathBuf;
use web_time::Instant;

#[easy_ext::ext(ExchangeExt)]
pub impl App {
    /// Asks where to write the modelled elements as STEP, and writes them there.
    fn export_step(&mut self) -> Task<Message> {
        if self.modeller.model.is_empty() {
            self.status = Status::Error("Nothing is modelled yet".to_string());
            return Task::none();
        }
        let title = self.model.as_ref().and_then(|m| m.path.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Model".to_string());
        let model = self.modeller.model.clone();
        let of = title.clone();
        text_task(title, ("STEP", &["step", "stp"], "model/step"), self.document_folder(), move || step_text(&model, &of))
    }

    /// Asks where to write the analysis model of the modelled beams, columns and members, and
    /// writes it there.
    fn export_analysis(&mut self) -> Task<Message> {
        if !self.modeller.model.iter().any(|e| e.linear_kind().is_some_and(bim_core::LinearKind::is_member)) {
            self.status = Status::Error("No beams or columns are modelled yet".to_string());
            return Task::none();
        }
        let title = self.model.as_ref().and_then(|m| m.path.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Model".to_string());
        let of = title.clone();
        let (model, library) = (self.modeller.model.clone(), self.library.clone());
        text_task(title, ("sam-json", &["samjson"], "application/json"), self.document_folder(), move || analysis_text(&model, &of, &library))
    }
}

/// The STEP text of `model`. An element without an exact solid is left out of it; the rest is
/// written.
fn step_text(model: &bim_core::Model, title: &str) -> Result<String, String> {
    let (text, _left_out) = bim_core::exact::step(model, title).map_err(|e| format!("Cannot export STEP: {e}"))?;
    Ok(text)
}

/// The analysis model of `model` as text, the members of a type of what `library` says it is of.
pub fn analysis_text(model: &bim_core::Model, title: &str, library: &bim_library::Library) -> Result<String, String> {
    let material = |e: &bim_core::Element| library.material(&crate::to_viewer::linear_type_of(e, library)?.material).map(|m| m.name(bim_library::Lang::En).to_string());
    crate::structural::of_modelled::sam_json(model, title, &material).ok_or_else(|| "No beams or columns are modelled yet".to_string())
}

/// A kind of file: its name in the dialog, its extensions, and its media type.
type FileKind = (&'static str, &'static [&'static str], &'static str);

#[cfg(not(target_arch = "wasm32"))]
fn text_task(title: String, (kind, extensions, _): FileKind, folder: Option<PathBuf>, text: impl FnOnce() -> Result<String, String> + Send + 'static) -> Task<Message> {
    let mut dialog = crate::app::dialog_titled("Export").set_file_name(format!("{title}.{}", extensions[0])).add_filter(kind, extensions);
    if let Some(folder) = folder {
        dialog = dialog.set_directory(folder);
    }
    crate::app::ask(
        dialog,
        move |dialog| async move {
            let path = dialog.save_file().await?.path().to_path_buf();
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let start = Instant::now();
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let written = text().and_then(|text| {
                    // the dialog asked before replacing a file
                    crate::export::write_file(&path, true, |out| out.write_all(text.as_bytes())).map_err(|e| format!("Cannot export {name}: {e}"))
                });
                let _ = tx.send(written.map(|()| (path, start.elapsed().as_secs_f32())));
            });
            Some(rx.await.unwrap_or_else(|_| Err("export thread stopped".to_string())))
        },
        Message::Exported,
    )
}

/// The browser has no save dialog: the file goes to the downloads.
#[cfg(target_arch = "wasm32")]
fn text_task(title: String, (_, extensions, media): FileKind, _folder: Option<PathBuf>, text: impl FnOnce() -> Result<String, String> + Send + 'static) -> Task<Message> {
    Task::perform(
        async move {
            crate::ui::host_io::next_frame().await;
            let start = Instant::now();
            let name = format!("{title}.{}", extensions[0]);
            let done = match text() {
                Ok(text) => crate::ui::host_io::deliver(name, text.into_bytes(), media, crate::app::generated_language()).await,
                Err(e) => Err(e),
            };
            Some(done.map(|name| (PathBuf::from(name), start.elapsed().as_secs_f32())))
        },
        Message::Exported,
    )
}
