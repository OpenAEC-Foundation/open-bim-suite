use super::*;

/// Loads a file (or files that layer into one model) on a worker thread. A load that is
/// cancelled gives no message: whoever cancelled it has answered for it ([`loaders::Progress`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_task(sources: Vec<loaders::Source>, progress: Arc<loaders::Progress>) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            let reading = progress.clone();
            std::thread::spawn(move || {
                // the model first: its drawings are read while it shows (`later`)
                let read = loaders::load_first(&sources, &reading).map(Arc::new);
                if reading.answer() {
                    let _ = tx.send(read);
                }
            });
            match rx.await {
                Ok(read) => Some(read),
                Err(_) => progress.answer().then(|| Err("loader thread stopped".to_string())),
            }
        },
        |read| read,
    )
    .and_then(|read| Task::done(Message::Loaded(read)))
}

/// Builds the edges of `layers` for snapping on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
pub fn edges_task(model: Arc<Model>, layers: Vec<usize>) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            let id = model.id;
            std::thread::spawn(move || {
                let _ = tx.send(crate::measure::Edges::build(&model, &layers));
            });
            rx.await.unwrap_or(crate::measure::Edges(id, Vec::new()))
        },
        Message::MeasureEdges,
    )
}

/// Builds the edges of `layers` in the browser (no threads there): after the next frame, so the
/// tool shows as chosen first.
#[cfg(target_arch = "wasm32")]
pub fn edges_task(model: Arc<Model>, layers: Vec<usize>) -> Task<Message> {
    Task::perform(
        async move {
            crate::ui::host_io::next_frame().await;
            crate::measure::Edges::build(&model, &layers)
        },
        Message::MeasureEdges,
    )
}

/// Loads a file in the browser (no threads there): after the next frame, so the loading card
/// shows first.
#[cfg(target_arch = "wasm32")]
pub fn load_task(sources: Vec<loaders::Source>, progress: Arc<loaders::Progress>) -> Task<Message> {
    Task::perform(
        async move {
            crate::ui::host_io::next_frame().await;
            // (cancelled in that frame: nothing is read)
            let read = loaders::load_stack(&sources, &progress).map(Arc::new);
            progress.answer().then_some(read)
        },
        |read| read,
    )
    .and_then(|read| Task::done(Message::Loaded(read)))
}

/// A dialog with a title, that starts in the work folder where there is one.
pub fn dialog_titled(title: impl Into<String>) -> rfd::AsyncFileDialog {
    let dialog = rfd::AsyncFileDialog::new().set_title(title);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(work) = crate::ui::host_io::work_folder() {
        return dialog.set_directory(work);
    }
    dialog
}

/// As [`dialog_titled`], started in the folder of `file` (see `dialog_folder`).
#[cfg(not(target_arch = "wasm32"))]
pub fn dialog_beside(title: impl Into<String>, file: Option<&std::path::Path>) -> rfd::AsyncFileDialog {
    let dialog = rfd::AsyncFileDialog::new().set_title(title);
    match crate::ui::host_io::dialog_folder(file.and_then(std::path::Path::parent).map(PathBuf::from), crate::ui::host_io::work_folder()) {
        Some(folder) => dialog.set_directory(folder),
        None => dialog,
    }
}

/// Every file dialog of the app: it belongs to the window, so it opens in front of it and not
/// behind it. `work` asks with it and does what follows; `then` makes the message of the answer.
#[cfg(not(target_arch = "wasm32"))]
pub fn ask<F, M>(dialog: rfd::AsyncFileDialog, work: impl FnOnce(rfd::AsyncFileDialog) -> F + Send + 'static, then: impl FnOnce(F::Output) -> M + Send + 'static) -> Task<M>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
    M: Send + 'static,
{
    // (each step comes once; a `then` of a task could come more often)
    let (mut dialog, mut rest) = (Some(dialog), Some((work, then)));
    iced::window::latest()
        .then(move |id| match (dialog.take(), id) {
            (Some(dialog), Some(id)) => iced::window::run(id, move |window| dialog.set_parent(window)),
            (Some(dialog), None) => Task::done(dialog),
            (None, _) => Task::none(),
        })
        .then(move |dialog| match rest.take() {
            Some((work, then)) => Task::perform(work(dialog), then),
            None => Task::none(),
        })
}

/// In the browser: its own file picker.
#[cfg(target_arch = "wasm32")]
pub fn ask<F, M>(dialog: rfd::AsyncFileDialog, work: impl FnOnce(rfd::AsyncFileDialog) -> F + 'static, then: impl FnOnce(F::Output) -> M + 'static) -> Task<M>
where
    F: std::future::Future + 'static,
    F::Output: 'static,
    M: 'static,
{
    Task::perform(work(dialog), then)
}

/// What [`ask_path`] asks for.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// A file to open.
    Open,
    /// Where to save a file.
    Save,
    /// A folder.
    Folder,
}

/// Asks for a path alone (see [`ask`]); none when the dialog is closed.
#[cfg(not(target_arch = "wasm32"))]
pub fn ask_path<M: Send + 'static>(dialog: rfd::AsyncFileDialog, asked: Asked, then: impl FnOnce(Option<PathBuf>) -> M + Send + 'static) -> Task<M> {
    ask(
        dialog,
        move |dialog| async move {
            let file = match asked {
                Asked::Open => dialog.pick_file().await,
                Asked::Save => dialog.save_file().await,
                Asked::Folder => dialog.pick_folder().await,
            };
            file.map(|f| f.path().to_path_buf())
        },
        then,
    )
}

/// Asks for a model file: the native dialog on the desktop, the browser's file picker on the web
/// (which hands over the bytes, not a path).
pub fn pick_model_task(add: bool) -> Task<Message> {
    let mut exts = loaders::supported_extensions();
    exts.sort_unstable();
    // a scan project file opens as the scans it lists
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    exts.push(crate::app::kinds::pointcloud::base::PROJECT_EXTENSION);
    let dialog = dialog_titled(if add { "Add 3D model" } else { "Open 3D model" }).add_filter("3D models", &exts).add_filter("All files", &["*"]);
    ask(
        dialog,
        move |dialog| async move {
            // adding: several files at once
            let files = if add { dialog.pick_files().await.unwrap_or_default() } else { dialog.pick_file().await.into_iter().collect() };
            let mut sources = Vec::new();
            for file in files {
                #[cfg(not(target_arch = "wasm32"))]
                sources.push(loaders::Source::File(file.path().to_path_buf()));
                #[cfg(target_arch = "wasm32")]
                sources.push(loaders::Source::Bytes { name: file.file_name(), data: Arc::new(file.read().await) });
            }
            sources
        },
        move |mut sources: Vec<loaders::Source>| match (add, sources.len()) {
            (true, 2..) => Message::AddSeveral(sources),
            (true, _) => Message::AddPicked(sources.pop()),
            (false, _) => Message::Picked(sources.pop()),
        },
    )
}

/// "Open folder": a model kept as a folder, such as a Tekla model folder (desktop only).
pub fn pick_folder_task() -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        ask_path(dialog_titled("Open model folder"), Asked::Folder, |folder| Message::Picked(folder.map(loaders::Source::File)))
    }
    #[cfg(target_arch = "wasm32")]
    Task::none()
}

/// The file name offered for "Save as": the model's name in the first writer's format.
fn save_name(model: &Model) -> String {
    let stem = model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    if export::source::is_archive(&model.path) {
        return format!("{}.studio.ifcx", &stem[..stem.len()-7]);
    }
    format!("{stem}.{}", export::registry()[0].extensions()[0])
}

/// Asks where to write the film of how the model is built: a video, or its USD stage alone.
#[cfg(not(target_arch = "wasm32"))]
pub fn build_film_dialog_task(model: &Model) -> Task<Message> {
    let name = model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    let dialog = dialog_beside("Build film", Some(&model.path)).set_file_name(format!("{name}.mp4")).add_filter("Video (MP4)", &["mp4"]).add_filter("USD", &["usda"]);
    ask_path(dialog, Asked::Save, Message::BuildFilmPicked)
}

/// Asks where to write the film of the agents at work.
#[cfg(not(target_arch = "wasm32"))]
pub fn crew_film_dialog_task(model: Option<&Model>) -> Task<Message> {
    let picked = |path| Message::Crew(crate::app::common::crew::CrewMessage::FilmPicked(path));
    let name = model.and_then(|m| m.path.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "agents".into());
    let dialog = dialog_beside("Film", model.map(|m| m.path.as_path())).set_file_name(format!("{name}.mp4")).add_filter("Video (MP4)", &["mp4"]);
    ask_path(dialog, Asked::Save, picked)
}

#[cfg(target_arch = "wasm32")]
pub fn crew_film_dialog_task(_model: Option<&Model>) -> Task<Message> {
    Task::done(Message::BuildFilmDone(Err("A film needs the desktop app".into())))
}

/// Asks where to write the still.
#[cfg(not(target_arch = "wasm32"))]
pub fn render_dialog_task(model: &Model) -> Task<Message> {
    let name = model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    let dialog = dialog_beside("Render", Some(&model.path)).set_file_name(format!("{name}.png")).add_filter("PNG", &["png"]);
    ask_path(dialog, Asked::Save, Message::RenderPicked)
}

#[cfg(target_arch = "wasm32")]
pub fn render_dialog_task(_model: &Model) -> Task<Message> {
    Task::done(Message::BuildFilmDone(Err("Rendering needs the desktop app".into())))
}

/// Renders the still on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
pub fn render_task(model: Arc<Model>, path: PathBuf, shot: crate::build_film::Shot) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::build_film::still(&model, &path, Some(shot)).map(|said| (path, said)));
            });
            rx.await.unwrap_or_else(|_| Err("render thread stopped".to_string()))
        },
        Message::BuildFilmDone,
    )
}

#[cfg(target_arch = "wasm32")]
pub fn render_task(_model: Arc<Model>, _path: PathBuf, _shot: crate::build_film::Shot) -> Task<Message> {
    Task::none()
}

/// A browser cannot start the program that renders the film.
#[cfg(target_arch = "wasm32")]
pub fn build_film_dialog_task(_model: &Model) -> Task<Message> {
    Task::done(Message::BuildFilmDone(Err("The build film needs the desktop app".into())))
}

/// Writes the film on a worker thread: rendering takes minutes.
#[cfg(not(target_arch = "wasm32"))]
pub fn build_film_task(model: Arc<Model>, path: PathBuf) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::build_film::render(&model, &path, crate::build_film::SECONDS).map(|said| (path, said)));
            });
            rx.await.unwrap_or_else(|_| Err("film thread stopped".to_string()))
        },
        Message::BuildFilmDone,
    )
}

#[cfg(target_arch = "wasm32")]
pub fn build_film_task(_model: Arc<Model>, _path: PathBuf) -> Task<Message> {
    Task::none()
}

/// Asks where to save the model, one filter per writer.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_dialog_task(model: &Model) -> Task<Message> {
    // several models open: this writes them as one model; the project file keeps them apart
    let title = if model.format == "Multiple models" { "Save all models as one merged model (Save project keeps them apart)" } else { "Save as" };
    let mut dialog = dialog_beside(title, Some(&model.path)).set_file_name(save_name(model));
    for w in &export::registry() {
        dialog = dialog.add_filter(w.name(), w.extensions());
    }
    ask_path(dialog, Asked::Save, Message::SavePicked)
}

/// The browser has no save dialog: the file goes to the downloads.
#[cfg(target_arch = "wasm32")]
pub fn save_dialog_task(model: &Model) -> Task<Message> {
    Task::done(Message::SavePicked(Some(PathBuf::from(save_name(model)))))
}

/// The model's name as a `.ifc`.
fn ifc_name(model: &Model) -> String {
    let stem = model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    format!("{stem}.ifc")
}

/// Asks where to save the model as a `.ifc` in `schema` (the dialog shows that schema's name).
#[cfg(not(target_arch = "wasm32"))]
pub fn ifc_dialog_task(model: &Model, schema: export::IfcSchema) -> Task<Message> {
    let dialog = dialog_beside(format!("Export {}", schema.label()), Some(&model.path)).set_file_name(ifc_name(model)).add_filter(schema.label(), &["ifc"]);
    ask_path(dialog, Asked::Save, Message::SavePicked)
}

/// The browser: the `.ifc` goes to the downloads.
#[cfg(target_arch = "wasm32")]
pub fn ifc_dialog_task(model: &Model, _schema: export::IfcSchema) -> Task<Message> {
    Task::done(Message::SavePicked(Some(PathBuf::from(ifc_name(model)))))
}

/// The IFCX file a project came from, shared with the save that is under way.
pub type OpenedFile = Arc<std::sync::Mutex<Option<export::ifcx_keep::Opened>>>;

/// Writes the model with the document to `path`. An IFCX file goes into the one it was opened
/// from (`opened`), which keeps what others wrote in it.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_model(opened: &OpenedFile, model: Arc<Model>, document: Document, path: &std::path::Path, replace: bool, ifc: export::IfcSchema) -> Result<(), String> {
    if !crate::loaders::has_extension(&path, &["ifcx"]) {
        return export::save_schema(&model, &document, path, replace, ifc);
    }
    let mut opened = opened.lock().unwrap_or_else(|e| e.into_inner());
    let saved = export::ifcx_keep::save(opened.as_ref(), model, document, path, replace).map_err(refused_text)?;
    *opened = saved;
    Ok(())
}

/// Why an IFCX file was not saved, and what can be done.
pub fn refused_text(refused: export::ifcx_keep::Refused) -> String {
    use export::ifcx_keep::Refused;
    let l = crate::app::generated_language();
    match refused {
        Refused::Clash(places) => {
            let more = places.len().saturating_sub(5);
            let mut named = places.into_iter().take(5).collect::<Vec<_>>().join(", ");
            if more > 0 {
                named += &l.text(" en nog {n}", " and {n} more").replace("{n}", &more.to_string());
            }
            l.text(
                "Niet opgeslagen: iemand anders wijzigde intussen hetzelfde in dit bestand: {places}. Sla op onder een andere naam, of open het bestand opnieuw.",
                "Not saved: someone else changed the same in this file in the meantime: {places}. Save under another name, or open the file again.",
            )
            .replace("{places}", &named)
        }
        Refused::Unclear(place) => l
            .text(
                "Niet opgeslagen: in {place} staan gegevens van een ander programma die verloren zouden gaan.",
                "Not saved: {place} holds data of another program that would be lost.",
            )
            .replace("{place}", &place),
        Refused::Placed(name) => l
            .text(
                "Niet opgeslagen: {name} hangt in dit bestand onder iets dat zelf verplaatst of gedraaid is. Sla op onder een andere naam.",
                "Not saved: in this file {name} hangs under something that is moved or turned itself. Save under another name.",
            )
            .replace("{name}", &name),
        Refused::Other(e) => e,
    }
}

/// Saves the model with the document on a worker thread; an existing file is only replaced when
/// `replace`.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_task(opened: OpenedFile, model: Arc<Model>, document: Document, path: PathBuf, replace: bool, ifc: export::IfcSchema) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let start = Instant::now();
                let _ = tx.send(write_model(&opened, model, document, &path, replace, ifc).map(|()| (path, start.elapsed().as_secs_f32())));
            });
            rx.await.unwrap_or_else(|_| Err("save thread stopped".to_string()))
        },
        Message::Saved,
    )
}

/// Saves the model in the browser: written in memory and handed over as a download, or stored
/// in Docs when the app runs in an environment.
#[cfg(target_arch = "wasm32")]
pub fn save_task(opened: OpenedFile, model: Arc<Model>, document: Document, path: PathBuf, _replace: bool, ifc: export::IfcSchema) -> Task<Message> {
    Task::perform(
        async move {
            crate::ui::host_io::next_frame().await;
            let start = Instant::now();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let ifcx = crate::loaders::has_extension(&path, &["ifcx"]);
            let (bytes, saved) = if ifcx {
                let from = opened.lock().unwrap_or_else(|e| e.into_inner()).clone();
                export::ifcx_keep::bytes(from.as_ref(), model, document, &name).map_err(refused_text)?
            } else {
                (export::to_bytes_schema(&model, &document, &name, ifc)?, None)
            };
            let (mime, l) = (export::writer_for(&name)?.mime(), crate::app::generated_language());
            // (the project itself is stored, a model in another format is a copy for the user)
            let name = if ifcx {
                crate::ui::host_io::save(name, bytes, mime, l).await?
            } else {
                crate::ui::host_io::deliver(name, bytes, mime, l).await?
            };
            if ifcx {
                *opened.lock().unwrap_or_else(|e| e.into_inner()) = saved;
            }
            // the environment may have given it another name
            Ok((path.with_file_name(name), start.elapsed().as_secs_f32()))
        },
        Message::Saved,
    )
}

/// An archive conversion never changes the open project or its save target.
#[cfg(not(target_arch = "wasm32"))]
pub fn source_archive_task(extract: bool) -> Task<Message> {
    let l = crate::app::generated_language();
    let dialog = if extract {
        dialog_titled(l.text("Bron-IFCX openen", "Open source IFCX")).add_filter("IFCX", &["ifcx"])
    } else {
        dialog_titled(l.text("Bronbestand kiezen voor volledig archief", "Select the file to archive")).add_filter("RVT / RFA", &["rvt", "rfa"])
    };
    ask_path(dialog, Asked::Open, move |input| input).then(move |input| match input {
        Some(input) => source_archive_to(input, extract, l),
        None => Task::done(Message::SourceFinished(None)),
    })
}

/// Asks where what is made of `input` goes, beside it, and makes it there.
#[cfg(not(target_arch = "wasm32"))]
fn source_archive_to(input: PathBuf, extract: bool, l: Language) -> Task<Message> {
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dialog = if extract {
        dialog_beside(l.text("Origineel uitpakken als nieuw bestand", "Extract original to a new file"), Some(&input)).set_file_name(format!("{}.rvt",stem.trim_end_matches(".source")))
            .add_filter("RVT",&["rvt"]).add_filter("RFA",&["rfa"])
    } else {
        dialog_beside(l.text("Bron-IFCX inclusief volledig origineel", "Save source IFCX with original"), Some(&input)).set_file_name(format!("{stem}.source.ifcx")).add_filter("IFCX",&["ifcx"])
    };
    ask(dialog, move |dialog| async move {
        let output = dialog.save_file().await?.path().to_path_buf();
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let result = if extract { export::source::unpack(&input,&output) } else { export::source::pack(&input,&output) };
            let _ = tx.send(result.map(|()| output));
        });
        Some(rx.await.unwrap_or_else(|_| Err(l.text("Conversie onderbroken", "Conversion interrupted").into())))
    },Message::SourceFinished)
}
