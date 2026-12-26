//! The crew in the window: what a remote command made becomes work to show, the window goes along
//! from the model to the views and the sheets, and the whole can be filmed. See
//! [`suite_app::app::common::crew`].
use crate::app::ext::*;
use crate::app::{App, Message, Status};
use iced::Task;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use suite_app::app::common::crew::{Before, CrewMessage, Job, Stage};
use suite_app::app::kinds::remote::base::RemoteCall;

/// The seconds a film of the whole project takes, and how fast the camera goes round meanwhile.
const FILM: f32 = 30.0;
const ORBIT: f32 = 8.0;

/// How long the work of modelling commands given one by one waits for the next of them before it
/// is shown, and how long at most (milliseconds).
const NEXT: u64 = 60;
const MOST: u64 = 500;

/// The commands of which the work is shown.
fn makes(cmd: &str) -> bool {
    matches!(cmd, "model_run" | "drawings" | "openings" | "place_model_point" | "place_service_points" | "place_service_runs" | "element_drawings" | "groups" | "reinforce")
}

#[easy_ext::ext(CrewExt)]
pub impl App {
    fn crew_before(&self) -> Before {
        Before {
            elements: self.modeller.model.iter().map(|e| e.id.0).collect(),
            grids: self.model.iter().flat_map(|m| m.project.grids.iter().map(|g| g.name.clone())).collect(),
            dimensions: self.crew_dimensions().into_iter().collect(),
            placed: self.crew_placed().into_iter().collect(),
        }
    }

    /// How many dimensions every view has.
    fn crew_dimensions(&self) -> Vec<(String, usize)> {
        let views = self.document.plans().iter().map(|p| &p.path).chain(self.document.sections().iter().map(|s| &s.path));
        views.filter_map(|p| Some((p.clone(), self.document.view_marks(p)?.0.len()))).collect()
    }

    /// How many views every sheet has.
    fn crew_placed(&self) -> Vec<(String, usize)> {
        self.document.sheets().iter().map(|s| (s.path.clone(), s.views.len())).collect()
    }

    /// Before `message` is handled: what modelling commands given one by one made is shown, all of
    /// it together, unless the message is the next of them. A click, a picture, a question: each
    /// finds the project as it is.
    fn show_waiting_before(&mut self, message: &Message) {
        let waits = match message {
            Message::Remote(call) => call.cmd.starts_with('_') || (call.cmd == "model_run" && call.args[crate::remote::LATER] == true),
            // (a frame moves the camera and the crew, and changes nothing)
            Message::Tick | Message::ShowWaiting => true,
            _ => false,
        };
        if !waits {
            self.show_waiting();
        }
    }

    /// Shows what modelling commands made and is not shown yet: the slow part of a change once,
    /// however many commands there were. It belongs to their steps and is none of its own.
    fn show_waiting(&mut self) {
        if self.remote.unshown.is_some() {
            let settled = !self.modeller.touched;
            self.show_modelled();
            if settled {
                self.settle_shown();
            }
        }
        // (also when something else showed the project meanwhile)
        if let Some(before) = self.crew.before.take() {
            self.crew_take(&before, None);
        }
    }

    /// Some time after a modelling command: its work is shown when no other came after it, or
    /// when it waited long enough.
    fn show_waiting_soon(&mut self) -> Task<Message> {
        let Some((first, last)) = self.remote.unshown else { return Task::none() };
        if last.elapsed().as_millis() as u64 >= NEXT || first.elapsed().as_millis() as u64 >= MOST {
            self.show_waiting();
            return Task::none();
        }
        Self::after_a_moment()
    }

    fn after_a_moment() -> Task<Message> {
        Task::perform(async { std::thread::sleep(std::time::Duration::from_millis(NEXT)) }, |_| Message::ShowWaiting)
    }

    /// The work of a command: what is there now and was not `before`.
    fn crew_take(&mut self, before: &Before, agent: Option<&str>) {
        let l = crate::app::generated_language();
        let agent = agent.filter(|n| !n.trim().is_empty()).map(|n| self.crew.named(n));
        let made: Vec<_> = self.modeller.model.iter().filter(|e| !before.elements.contains(&e.id.0)).map(|e| e.id).collect();
        let keys: Vec<_> = made.iter().filter_map(|id| self.shown_modelled(*id)).filter_map(|id| Some(self.model.as_ref()?.element_key(id))).collect();
        let jobs = self.crew_model_jobs(keys, |g| !before.grids.contains(&g.name), agent, l);
        // a building that was not there yet is brought into view
        let whole = before.elements.len() < made.len() / 2;
        self.crew.add(Stage::Model, jobs, whole);
        for (path, count) in self.crew_dimensions() {
            let first = before.dimensions.get(&path).copied().unwrap_or(0);
            if count > first {
                let jobs = self.crew_dimension_jobs(&path, first, agent, l);
                self.crew.add(Stage::View(Arc::from(path)), jobs, false);
            }
        }
        for (path, count) in self.crew_placed() {
            let first = before.placed.get(&path).copied().unwrap_or(0);
            if count > first {
                self.crew_cut(&Stage::Sheet(Arc::from(path.as_str())));
                let jobs = self.crew_sheet_jobs(&path, first, agent, l);
                self.crew.add(Stage::Sheet(Arc::from(path)), jobs, true);
            }
        }
        self.crew_units(false);
    }

    fn crew_stage(&self) -> Stage {
        match (&self.active_doc_sheet, self.shown_view()) {
            (Some(sheet), _) => Stage::Sheet(Arc::from(sheet.as_str())),
            (None, Some(view)) => Stage::View(Arc::from(view)),
            _ => Stage::Model,
        }
    }

    /// The drawings of a stage are there before it is shown.
    fn crew_cut(&mut self, stage: &Stage) {
        let views: Vec<String> = match stage {
            Stage::Model => Vec::new(),
            Stage::View(v) => vec![v.to_string()],
            Stage::Sheet(s) => self.document.sheet(s).map_or(Vec::new(), |s| s.views.iter().map(|v| v.plan.clone()).collect()),
        };
        for view in views {
            self.cut_view(&view);
        }
    }

    fn crew_go(&mut self, stage: &Stage) -> Task<Message> {
        if self.crew_stage() == *stage {
            return Task::none();
        }
        self.crew_cut(stage);
        match stage {
            Stage::Model => self.select_tab(0),
            Stage::View(v) => self.update(Message::OpenPlan(v.clone())),
            Stage::Sheet(s) => self.update(Message::OpenDocSheet(s.clone())),
        }
    }

    /// A remote command, its work put to the crew. The command finds the view that shows as it left
    /// it, wherever the crew is.
    fn remote_with_crew(&mut self, mut call: RemoteCall) -> Task<Message> {
        if let Err(why) = crate::remote::hold_to_work_folder(&call.cmd, &mut call.args) {
            call.answer(Err(why));
            return Task::none();
        }
        if call.cmd == "show" {
            let (answer, task) = match self.crew_show(&call.args) {
                Ok((answer, task)) => (Ok(answer), task),
                Err(why) => (Err(why), Task::none()),
            };
            call.answer(answer);
            return task;
        }
        if matches!(call.cmd.as_str(), "open_file" | "new_project") {
            self.crew_end();
        }
        let waited = self.remote.unshown.is_some();
        if !self.crew.on || !self.remote.enabled {
            let task = self.remote(call);
            return if !waited && self.remote.unshown.is_some() { Task::batch([task, Self::after_a_moment()]) } else { task };
        }
        // a picture for the agent shows its work whole: it waits until the crew is done, which
        // then hurries
        if call.cmd == "screenshot" && self.crew.busy() {
            self.crew.waiting.push(call);
            return Task::none();
        }
        let mut tasks = Vec::new();
        let away = self.crew.home.is_some() && call.cmd != "model_run" && !call.cmd.starts_with('_');
        let here = self.crew_stage();
        if away && self.crew.act().is_some_and(|(a, _)| a.stage == here) {
            if let Some(home) = self.crew.home.take() {
                tasks.push(self.crew_go(&home));
            }
        }
        if makes(&call.cmd) {
            let agent = call.args.get("agent").and_then(Value::as_str).map(str::to_string);
            let before = self.crew.before.take().unwrap_or_else(|| self.crew_before());
            tasks.push(self.remote(call));
            if self.remote.unshown.is_some() {
                // the crew puts it in its place when it is shown
                self.crew.before = Some(before);
                if !waited {
                    tasks.push(Self::after_a_moment());
                }
            } else {
                self.crew_take(&before, agent.as_deref());
            }
        } else {
            tasks.push(self.remote(call));
        }
        // back to where the crew was
        if let Some(stage) = self.crew.act().filter(|_| away && self.crew.playing()).map(|(a, _)| a.stage.clone()) {
            let now = self.crew_stage();
            if now != stage {
                self.crew.home = Some(now);
                tasks.push(self.crew_go(&stage));
            }
        }
        Task::batch(tasks)
    }

    /// The command `show`: how the work of agents is shown, the whole project built once more,
    /// and a film of it.
    fn crew_show(&mut self, a: &Value) -> Result<(Value, Task<Message>), String> {
        let number = |key: &str, lo: f64, hi: f64| match a.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_f64().filter(|n| (lo..=hi).contains(n)).map(|n| Some(n as f32)).ok_or_else(|| format!("{key}: a number from {lo} to {hi}")),
        };
        let yes = |key: &str| a.get(key).and_then(Value::as_bool);
        let (agents, seconds, orbit, fps) = (number("agents", 1.0, 24.0)?, number("seconds", 0.0, 600.0)?, number("orbit", -90.0, 90.0)?, number("fps", 5.0, 60.0)?);
        let film = match a.get("film").and_then(Value::as_str) {
            Some(path) => Some(crate::remote::film_target(path, yes("overwrite").unwrap_or(false))?),
            None => None,
        };
        if let Some(n) = agents {
            self.crew.staff(n as usize);
        }
        for name in a.get("names").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).take(24) {
            self.crew.named(name);
        }
        if let Some(s) = seconds {
            self.crew.seconds = (s > 0.0).then_some(s);
        }
        if let Some(o) = orbit {
            self.crew.orbit = o;
        }
        if let Some(on) = yes("on") {
            self.crew.on = on;
            if !on {
                self.crew_end();
            }
        }
        if yes("stop") == Some(true) {
            self.crew_end();
        }
        let mut task = Task::none();
        if yes("play") == Some(true) || film.is_some() {
            if film.is_some() {
                self.crew_film(film, fps.unwrap_or(30.0) as u32, a.get("area").and_then(Value::as_str) == Some("window"))?;
            }
            if let Err(why) = self.crew_play() {
                self.crew_end();
                return Err(why);
            }
            task = self.crew_step(0.0);
        }
        Ok((self.crew_said(), task))
    }

    fn crew_said(&self) -> Value {
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut out = json!({
            "on": self.crew.on, "agents": self.crew.agents.iter().map(|a| &a.name).collect::<Vec<_>>(), "seconds": self.crew.seconds, "orbit": self.crew.orbit,
            "playing": self.crew.busy(), "seconds_left": (self.crew.left() * 10.0).round() / 10.0,
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(film) = &self.crew.film {
                out["filming"] = json!({ "file": film.path.display().to_string(), "frames": film.frames });
            }
            if let Some((path, outcome)) = &self.crew.filmed {
                out["film"] = match &*outcome.lock().unwrap_or_else(|e| e.into_inner()) {
                    None => json!({ "file": path.display().to_string(), "state": "being written" }),
                    Some(Ok(said)) => json!({ "file": path.display().to_string(), "state": "ready", "about": said }),
                    Some(Err(why)) => json!({ "file": path.display().to_string(), "state": "failed", "error": why }),
                };
            }
        }
        out
    }

    /// The whole project as work for the crew: the model from the ground up, then the views with
    /// their dimensions, then the sheets.
    fn crew_play(&mut self) -> Result<(), String> {
        let l = crate::app::generated_language();
        self.crew.finish();
        let keys: Vec<_> = self.model.iter().flat_map(|m| m.layers.iter().flat_map(|layer| layer.elements.iter().map(|e| m.element_key(e.0)))).collect();
        let mut acts: Vec<(Stage, Vec<Job>)> = vec![(Stage::Model, self.crew_model_jobs(keys, |_| true, None, l))];
        let views: Vec<String> = self.document.plans().iter().map(|p| p.path.clone()).chain(self.document.sections().iter().map(|s| s.path.clone())).collect();
        for path in views {
            acts.push((Stage::View(Arc::from(path.as_str())), self.crew_dimension_jobs(&path, 0, None, l)));
        }
        let sheets: Vec<String> = self.document.sheets().iter().map(|s| s.path.clone()).collect();
        for path in sheets {
            let stage = Stage::Sheet(Arc::from(path.as_str()));
            self.crew_cut(&stage);
            acts.push((stage, self.crew_sheet_jobs(&path, 0, None, l)));
        }
        acts.retain(|(_, jobs)| !jobs.is_empty());
        if acts.is_empty() {
            return Err("there is nothing to build: open or make a project first".into());
        }
        // the model takes the most of the time
        let weight = |s: &Stage| if *s == Stage::Model { 4.0 } else { 1.0 };
        let whole: f32 = acts.iter().map(|(s, _)| weight(s)).sum();
        let total = self.crew.seconds;
        for (stage, jobs) in acts {
            self.crew.seconds = total.map(|t| t * weight(&stage) / whole);
            self.crew.add(stage, jobs, true);
        }
        self.crew.seconds = total;
        self.sel.clear();
        self.selection_changed();
        self.crew_units(false);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn crew_film(&mut self, path: Option<PathBuf>, fps: u32, window: bool) -> Result<(), String> {
        if self.crew.film.is_some() {
            return Err("a film is being taken".into());
        }
        let path = path.ok_or("no file")?;
        self.crew.film = Some(suite_app::app::common::crew_film::Film::new(path, fps, window)?);
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    fn crew_film(&mut self, _: Option<PathBuf>, _: u32, _: bool) -> Result<(), String> {
        Err("A film needs the desktop app".into())
    }

    /// Everything is there at once, and a film ends here.
    fn crew_end(&mut self) {
        self.crew.finish();
        self.crew.home = None;
        self.crew_units(false);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(film) = self.crew.film.take() {
            let path = film.path.clone();
            self.crew.filmed = Some((path, film.close()));
        }
    }

    /// A frame of the window: the crew goes on by the time that passed, or a film by a frame.
    fn crew_frame(&mut self) -> Task<Message> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(film) = &mut self.crew.film {
            return match film.wait {
                None => Task::none(),
                Some(0) => {
                    film.wait = None;
                    iced::window::latest().and_then(iced::window::screenshot).map(|s| Message::Crew(CrewMessage::Shot(s)))
                }
                Some(n) => {
                    film.wait = Some(n - 1);
                    Task::none()
                }
            };
        }
        if !self.crew.busy() {
            return Task::none();
        }
        let dt = self.crew.since_last();
        self.crew_step(dt)
    }

    /// The crew goes on by `dt` seconds.
    fn crew_step(&mut self, dt: f32) -> Task<Message> {
        if let Some(stage) = self.crew.stage_to_set() {
            let now = self.crew_stage();
            let mut task = Task::none();
            if now != stage {
                if !self.crew.own() {
                    self.crew.home.get_or_insert(now);
                }
                task = self.crew_go(&stage);
            }
            // (a film shows the model as large as it goes, wherever the camera stood)
            if self.crew.act().is_some_and(|(a, _)| a.fit) || self.crew.films_view() && stage == Stage::Model {
                if self.crew.films_view() {
                    self.fit_close(stage == Stage::Model && self.crew.orbit != 0.0);
                } else {
                    self.fit();
                }
            }
            self.crew.start();
            self.crew_units(false);
            return task;
        }
        if self.crew.act().is_some_and(|(a, _)| a.stage == Stage::Model) && self.crew.orbit != 0.0 && self.crew_stage() == Stage::Model {
            self.anim = None;
            self.camera.yaw += self.crew.orbit.to_radians() * dt;
        }
        if self.crew.advance(dt) {
            self.crew_units(false);
        }
        if self.crew.busy() {
            return Task::none();
        }
        // done: back to what showed, and the pictures that waited
        let mut tasks = Vec::new();
        if let Some(home) = self.crew.home.take() {
            tasks.push(self.crew_go(&home));
        }
        for call in std::mem::take(&mut self.crew.waiting) {
            tasks.push(self.remote(call));
        }
        Task::batch(tasks)
    }

    fn crew_update(&mut self, message: CrewMessage) -> Task<Message> {
        match message {
            CrewMessage::Toggle => {
                self.crew.on = !self.crew.on;
                if !self.crew.on {
                    self.crew_end();
                }
                Task::none()
            }
            CrewMessage::Play => match self.crew_play() {
                Ok(()) => self.crew_step(0.0),
                Err(why) => {
                    self.status = Status::Error(why);
                    Task::none()
                }
            },
            CrewMessage::FilmDialog => crate::app::tasks::crew_film_dialog_task(self.model.as_deref()),
            CrewMessage::FilmPicked(None) => Task::none(),
            CrewMessage::FilmPicked(Some(mut path)) => {
                if path.extension().is_none() {
                    path.set_extension("mp4");
                }
                let kept = (self.crew.seconds, self.crew.orbit);
                (self.crew.seconds, self.crew.orbit) = (Some(kept.0.unwrap_or(FILM)), if kept.1 == 0.0 { ORBIT } else { kept.1 });
                let started = self.crew_film(Some(path), 30, false).and_then(|()| self.crew_play());
                self.crew.seconds = kept.0;
                if let Err(why) = started {
                    self.crew_end();
                    self.crew.orbit = kept.1;
                    self.status = Status::Error(why);
                    return Task::none();
                }
                self.crew_step(0.0)
            }
            #[cfg(target_arch = "wasm32")]
            CrewMessage::Shot(_) => Task::none(),
            #[cfg(not(target_arch = "wasm32"))]
            CrewMessage::Shot(shot) => {
                let Some(film) = &self.crew.film else { return Task::none() };
                let (fps, whole) = (film.fps, film.window);
                let (w, h, rgba) = self.shot_area(&shot, !whole);
                if let Some(Err(why)) = self.crew.film.as_mut().map(|f| f.add(w, h, rgba)) {
                    self.crew_end();
                    self.status = Status::Error(why);
                    return Task::none();
                }
                if !self.crew.busy() {
                    let said = self.crew.film.as_ref().map(|f| f.path.display().to_string()).unwrap_or_default();
                    self.crew_end();
                    self.status = Status::Loaded(said);
                    return Task::none();
                }
                let task = self.crew_step(1.0 / fps as f32);
                if let Some(film) = &mut self.crew.film {
                    // (the frame that shows this step has to be drawn first)
                    film.wait = Some(1);
                }
                task
            }
        }
    }
}
