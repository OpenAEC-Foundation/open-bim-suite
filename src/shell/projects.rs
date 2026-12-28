use super::*;

impl Studio {
    /// A new, empty project in a tab after the others, shown.
    pub(super) fn new_project(&mut self) {
        let fresh = self.app.new_project();
        self.parked.push((self.project, std::mem::replace(&mut self.app, fresh)));
        self.project = self.next_project;
        self.next_project += 1;
        self.tabs.push(self.project);
    }

    /// Shows project `id`: the window's settings go with it.
    pub(super) fn show_project(&mut self, id: u64) {
        let Some(k) = self.parked.iter().position(|(p, _)| *p == id) else { return };
        let (_, mut app) = self.parked.swap_remove(k);
        app.take_window_settings(&self.app);
        self.parked.push((self.project, std::mem::replace(&mut self.app, app)));
        self.project = id;
    }

    /// Closes project tab `i`: the tab beside it shows; the last one leaves an empty project.
    pub(super) fn close_project(&mut self, i: usize) {
        let Some(&id) = self.tabs.get(i) else { return };
        let app = if id == self.project { Some(&self.app) } else { self.parked.iter().find(|(p, _)| *p == id).map(|(_, a)| a) };
        if app.is_some_and(|a| a.unsaved()) {
            self.dialog = Some(Dialog::Unsaved(Some(i)));
            return;
        }
        self.close_project_now(i);
    }

    /// The names of the projects open with work not saved: the one shown first.
    pub(super) fn unsaved_projects(&self) -> Vec<String> {
        std::iter::once(&self.app)
            .chain(self.parked.iter().map(|(_, a)| a))
            .filter(|a| a.unsaved())
            .map(|a| a.model.as_ref().map_or_else(|| "model.ifcx".to_string(), |m| m.file_name()))
            .collect()
    }

    /// Closes project tab `i`, whatever it holds.
    pub(super) fn close_project_now(&mut self, i: usize) {
        let Some(&id) = self.tabs.get(i) else { return };
        // a file still loading for it stops: nothing is left that takes it, or the empty project
        // that comes in its place would
        let app = if id == self.project { Some(&self.app) } else { self.parked.iter().find(|(p, _)| *p == id).map(|(_, a)| a) };
        if let Some(Status::Loading { progress, .. }) = app.map(|a| &a.status) {
            progress.cancel();
        }
        if self.tabs.len() == 1 {
            self.app = self.app.new_project();
            crate::viewport::render::release_edges();
            return;
        }
        if id == self.project {
            let next = self.tabs[if i + 1 < self.tabs.len() { i + 1 } else { i - 1 }];
            self.show_project(next);
        }
        self.parked.retain(|(p, _)| *p != id);
        self.tabs.remove(i);
        crate::viewport::render::release_edges();
    }

    /// A dev build: notes the file project `id` opens, and whether that was the last file of the
    /// start (its tab is shown then).
    pub(super) fn dev_opens(&mut self, id: u64, message: &Message) -> bool {
        let Some(dev) = &mut self.dev else { return false };
        let file = match message {
            Message::Open(path) | Message::Picked(Some(crate::loaders::Source::File(path))) => path,
            _ => return false,
        };
        dev.opened.retain(|(p, _)| *p != id);
        dev.opened.push((id, file.clone()));
        if dev.to_open.first() == Some(file) {
            dev.to_open.remove(0);
            return dev.to_open.is_empty();
        }
        // the first file of the start, when it is the only one
        dev.to_open.is_empty() && dev.tab.is_some()
    }

    /// Whether the project tabs show: with more than one project, or one with a model (or loading).
    pub(super) fn shows_project_tabs(&self) -> bool {
        self.tabs.len() > 1 || self.app.busy()
    }

    /// The title of a project tab: its file, the file it loads, or a new project.
    pub(super) fn project_title(app: &App, l: Language) -> &str {
        match (&app.status, &app.model) {
            (Status::Loading { file, .. }, _) => file,
            (_, Some(m)) => Self::shown_model_name(m.path.file_name().and_then(|n| n.to_str()).unwrap_or("3D"), l),
            _ => l.text("Nieuw project", "New project"),
        }
    }

    /// The name of a model as its tab shows it: the combined model is called "3 models" in
    /// the data and "3 modellen" in Dutch.
    pub(super) fn shown_model_name(name: &str, l: Language) -> &str {
        thread_local! { static SHOWN: std::cell::RefCell<std::collections::HashMap<usize, &'static str>> = Default::default(); }
        match name.strip_suffix(" models").and_then(|n| n.parse::<usize>().ok()) {
            // a tab holds its title as long as the view: the few texts are made once
            Some(n) if l == Language::Dutch => SHOWN.with(|s| *s.borrow_mut().entry(n).or_insert_with(|| Box::leak(format!("{n} modellen").into_boxed_str()))),
            _ => name,
        }
    }
}
