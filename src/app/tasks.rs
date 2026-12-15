use super::*;

/// Loads a file (or files that layer into one model) on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_task(sources: Vec<loaders::Source>, progress: Arc<loaders::Progress>) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                // the model first: its drawings are read while it shows (`later`)
                let loaded = loaders::load_first(&sources, &progress).map(Arc::new);
                if let Ok(model) = &loaded {
                    if progress.preview.is_some() && model.project.geometry_coverage.is_some() {
                        let time = Instant::now();
                        let index = Arc::new(ExplodeIndex::new(model));
                        if let Ok(mut slot) = progress.scene_index.lock() { *slot = Some((model.id, index)); }
                        eprintln!("TIMING smc scene index {:?}", time.elapsed());
                    }
                }
                let _ = tx.send(loaded);
            });
            rx.await.unwrap_or_else(|_| Err("loader thread stopped".to_string()))
        },
        Message::Loaded,
    )
}

/// Builds the edges of `layers` for snapping on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn edges_task(model: Arc<Model>, layers: Vec<usize>) -> Task<Message> {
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
pub(in crate::app) fn edges_task(model: Arc<Model>, layers: Vec<usize>) -> Task<Message> {
    Task::perform(
        async move {
            crate::web::next_frame().await;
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
            crate::web::next_frame().await;
            loaders::load_stack(&sources, &progress).map(Arc::new)
        },
        Message::Loaded,
    )
}

/// Asks for a model file: the native dialog on the desktop, the browser's file picker on the web
/// (which hands over the bytes, not a path).
pub(in crate::app) fn pick_model_task(add: bool) -> Task<Message> {
    let mut exts = loaders::supported_extensions();
    exts.sort_unstable();
    Task::perform(
        async move {
            // a scan project file opens as the scans it lists
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            exts.push(scan_project::PROJECT_EXTENSION);
            let dialog = rfd::AsyncFileDialog::new()
                .set_title(if add { "Add 3D model" } else { "Open 3D model" })
                .add_filter("3D models", &exts)
                .add_filter("All files", &["*"]);
            #[cfg(not(target_arch = "wasm32"))]
            let dialog = match crate::managed::work_folder() {
                Some(work) => dialog.set_directory(work),
                None => dialog,
            };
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
pub(in crate::app) fn pick_folder_task() -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Task::perform(
            async move {
                let dialog = rfd::AsyncFileDialog::new().set_title("Open model folder");
                let dialog = match crate::managed::work_folder() {
                    Some(work) => dialog.set_directory(work),
                    None => dialog,
                };
                dialog.pick_folder().await.map(|f| loaders::Source::File(f.path().to_path_buf()))
            },
            Message::Picked,
        )
    }
    #[cfg(target_arch = "wasm32")]
    Task::none()
}

/// The file name offered for "Save as": the model's name in the first writer's format.
fn save_name(model: &Model) -> String {
    let stem = model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    format!("{stem}.{}", export::registry()[0].extensions()[0])
}

/// Asks where to write the film of how the model is built: a video, or its USD stage alone.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn build_film_dialog_task(model: &Model) -> Task<Message> {
    let name = model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    let mut dialog = rfd::AsyncFileDialog::new().set_title("Build film").set_file_name(format!("{name}.mp4")).add_filter("Video (MP4)", &["mp4"]).add_filter("USD", &["usda"]);
    if let Some(dir) = crate::managed::dialog_folder(model.path.parent().map(PathBuf::from), crate::managed::work_folder()) {
        dialog = dialog.set_directory(dir);
    }
    Task::perform(async move { dialog.save_file().await.map(|f| f.path().to_path_buf()) }, Message::BuildFilmPicked)
}

/// Asks where to write the still.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn render_dialog_task(model: &Model) -> Task<Message> {
    let name = model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    let mut dialog = rfd::AsyncFileDialog::new().set_title("Render").set_file_name(format!("{name}.png")).add_filter("PNG", &["png"]);
    if let Some(dir) = crate::managed::dialog_folder(model.path.parent().map(PathBuf::from), crate::managed::work_folder()) {
        dialog = dialog.set_directory(dir);
    }
    Task::perform(async move { dialog.save_file().await.map(|f| f.path().to_path_buf()) }, Message::RenderPicked)
}

#[cfg(target_arch = "wasm32")]
pub(in crate::app) fn render_dialog_task(_model: &Model) -> Task<Message> {
    Task::done(Message::BuildFilmDone(Err("Rendering needs the desktop app".into())))
}

/// Renders the still on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn render_task(model: Arc<Model>, path: PathBuf, shot: crate::build_film::Shot) -> Task<Message> {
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
pub(in crate::app) fn render_task(_model: Arc<Model>, _path: PathBuf, _shot: crate::build_film::Shot) -> Task<Message> {
    Task::none()
}

/// A browser cannot start the program that renders the film.
#[cfg(target_arch = "wasm32")]
pub(in crate::app) fn build_film_dialog_task(_model: &Model) -> Task<Message> {
    Task::done(Message::BuildFilmDone(Err("The build film needs the desktop app".into())))
}

/// Writes the film on a worker thread: rendering takes minutes.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn build_film_task(model: Arc<Model>, path: PathBuf) -> Task<Message> {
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
pub(in crate::app) fn build_film_task(_model: Arc<Model>, _path: PathBuf) -> Task<Message> {
    Task::none()
}

/// Asks where to save the model, one filter per writer.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn save_dialog_task(model: &Model) -> Task<Message> {
    // several models open: this writes them as one model; the project file keeps them apart
    let title = if model.format == "Multiple models" { "Save all models as one merged model (Save project keeps them apart)" } else { "Save as" };
    let mut dialog = rfd::AsyncFileDialog::new().set_title(title).set_file_name(save_name(model));
    if let Some(dir) = crate::managed::dialog_folder(model.path.parent().map(PathBuf::from), crate::managed::work_folder()) {
        dialog = dialog.set_directory(dir);
    }
    for w in &export::registry() {
        dialog = dialog.add_filter(w.name(), w.extensions());
    }
    Task::perform(async move { dialog.save_file().await.map(|f| f.path().to_path_buf()) }, Message::SavePicked)
}

/// The browser has no save dialog: the file goes to the downloads.
#[cfg(target_arch = "wasm32")]
pub(in crate::app) fn save_dialog_task(model: &Model) -> Task<Message> {
    Task::done(Message::SavePicked(Some(PathBuf::from(save_name(model)))))
}

/// The model's name as a `.ifc`.
fn ifc_name(model: &Model) -> String {
    let stem = model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    format!("{stem}.ifc")
}

/// Asks where to save the model as a `.ifc` in `schema` (the dialog shows that schema's name).
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn ifc_dialog_task(model: &Model, schema: export::IfcSchema) -> Task<Message> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title(format!("Export {}", schema.label())).set_file_name(ifc_name(model));
    if let Some(dir) = crate::managed::dialog_folder(model.path.parent().map(PathBuf::from), crate::managed::work_folder()) {
        dialog = dialog.set_directory(dir);
    }
    dialog = dialog.add_filter(schema.label(), &["ifc"]);
    Task::perform(async move { dialog.save_file().await.map(|f| f.path().to_path_buf()) }, Message::SavePicked)
}

/// The browser: the `.ifc` goes to the downloads.
#[cfg(target_arch = "wasm32")]
pub(in crate::app) fn ifc_dialog_task(model: &Model, _schema: export::IfcSchema) -> Task<Message> {
    Task::done(Message::SavePicked(Some(PathBuf::from(ifc_name(model)))))
}

/// Saves the model with the document on a worker thread; an existing file is only replaced when
/// `replace`.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_task(model: Arc<Model>, document: Document, path: PathBuf, replace: bool, ifc: export::IfcSchema) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let start = Instant::now();
                let _ = tx.send(export::save_schema(&model, &document, &path, replace, ifc).map(|()| (path, start.elapsed().as_secs_f32())));
            });
            rx.await.unwrap_or_else(|_| Err("save thread stopped".to_string()))
        },
        Message::Saved,
    )
}

/// Saves the model in the browser: written in memory and handed over as a download, or stored
/// in Docs when the app runs in an environment.
#[cfg(target_arch = "wasm32")]
pub fn save_task(model: Arc<Model>, document: Document, path: PathBuf, _replace: bool, ifc: export::IfcSchema) -> Task<Message> {
    Task::perform(
        async move {
            crate::web::next_frame().await;
            let start = Instant::now();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let bytes = export::to_bytes_schema(&model, &document, &name, ifc)?;
            if crate::host::present() {
                crate::host::save(&name, &bytes).await?;
            } else {
                crate::web::download(&name, &bytes, export::writer_for(&name)?.mime())?;
            }
            Ok((path, start.elapsed().as_secs_f32()))
        },
        Message::Saved,
    )
}
