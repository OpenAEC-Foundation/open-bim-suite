//! A button by its fixed name (`file.save`, `view.wireframe`): what stands on the ribbon, in a
//! menu or under a shortcut, run as a click on it does, whatever page of the ribbon is open.
use super::*;
use openaec_ui::design::command::{Command, CommandKind};
use serde_json::{json, Value};

fn told(command: &Command<Msg>) -> Value {
    let mut out = json!({ "id": command.id, "label": command.label, "enabled": command.enabled });
    if let Some(keys) = command.shortcut_label() {
        out["shortcut"] = json!(keys);
    }
    if let Some(about) = command.detail.filter(|d| !d.is_empty()) {
        out["about"] = json!(about);
    }
    match command.kind {
        CommandKind::Toggle(on) | CommandKind::Mode(on) => out["on"] = json!(on),
        CommandKind::Dialog => out["asks"] = json!(true),
        CommandKind::Action => {}
    }
    out
}

/// The buttons that have a word of the search, those with the most words first.
fn found(commands: &[Command<Msg>], search: &str, max: usize) -> Value {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let mut hits: Vec<(usize, &Command<Msg>)> = commands
        .iter()
        .map(|c| {
            let text = format!("{} {} {}", c.id, c.label, c.detail.unwrap_or_default()).to_lowercase();
            (words.iter().filter(|w| text.contains(w.as_str())).count(), c)
        })
        .filter(|(n, _)| *n > 0)
        .collect();
    hits.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    json!({ "total": hits.len(), "buttons": hits.iter().take(max).map(|(_, c)| told(c)).collect::<Vec<_>>() })
}

/// A button of the window as the list of commands has it.
pub struct Button {
    /// Its fixed name on the ribbon, in a menu and under its shortcut (`file.save-as`).
    pub id: &'static str,
    /// What it does, in English: its label, and what its tooltip says more.
    pub about: String,
    /// It asks for a file in a window.
    pub asks: bool,
    /// The products it is a button of, by their keys (`modeller`).
    pub products: Vec<&'static str>,
}

/// Every button and shortcut of every product of the suite, each once.
pub fn every_button() -> Vec<Button> {
    crate::app::wiring::install();
    let mut studio = Studio::new(crate::app::App::default()).with_edition(crate::product::Edition::Studio);
    studio.set_look(None, Some(openaec_ui::Language::English));
    let mut all: Vec<Button> = Vec::new();
    for product in crate::product::Product::ALL {
        studio.set_product(product);
        for command in studio.default_commands() {
            if let Some(known) = all.iter_mut().find(|b| b.id == command.id) {
                known.products.push(product.key());
                continue;
            }
            let label = command.label.trim_end_matches('…').trim();
            let about = match command.detail.filter(|d| !d.is_empty() && *d != command.label) {
                Some(more) => format!("{label}: {more}"),
                None => label.to_string(),
            };
            all.push(Button { id: command.id, about, asks: command.kind == CommandKind::Dialog, products: vec![product.key()] });
        }
    }
    all
}

impl Studio {
    /// A click on Save writes the open file, which an agent may do only in the folder it is given.
    /// Plug-ins, which are held to no folder, are left to the person at the window.
    pub(super) fn may_save(&self, messages: &[Msg], args: &Value) -> Result<(), String> {
        for mut message in messages {
            while let Msg::RibbonRun(inner) = message {
                message = inner;
            }
            // (Ctrl+S is that button too)
            let by_key = match message {
                Msg::Key(press) | Msg::KeyDown(press) => self.find_key(&press.key, press.modifiers),
                _ => None,
            };
            let message = by_key.as_ref().unwrap_or(message);
            if matches!(message, Msg::Plugins(_)) {
                return Err("plug-ins are installed, switched on and started by the person at the window only".into());
            }
            if let (Msg::App(Message::Save), Some(crate::app::SaveTarget::Model(path, _) | crate::app::SaveTarget::Project(path))) = (message, &self.app.save_target) {
                crate::remote::choice::may_save(args, path)?;
            }
        }
        Ok(())
    }

    /// `ui_button`: without `id` the names of the buttons, or those a `search` finds; with it that
    /// button is pressed.
    pub(super) fn button_command(&mut self, call: crate::remote::RemoteCall) -> Task<Msg> {
        let commands = self.commands();
        let args = &call.args;
        let Some(id) = args.get("id").and_then(Value::as_str) else {
            let search = args.get("search").and_then(Value::as_str).unwrap_or_default();
            let max = args.get("max").and_then(Value::as_u64).unwrap_or(20) as usize;
            call.answer(Ok(if search.trim().is_empty() { json!({ "names": commands.iter().map(|c| c.id).collect::<Vec<_>>() }) } else { found(&commands, search, max) }));
            return Task::none();
        };
        let pressed = (|| {
            let command = commands.iter().find(|c| c.id == id).ok_or_else(|| format!("there is no button '{id}'; without id this command gives all names"))?;
            if !command.enabled {
                return Err(format!("'{}' ({id}) cannot be used now, as its button in the window is grey", command.label));
            }
            let mut messages = vec![command.message.clone()];
            if let Some(path) = args.get("file_path") {
                if let Some(schema) = files::choose(&mut messages, path, args["overwrite"].as_bool() == Some(true))? {
                    self.app.save_schema = schema;
                }
            } else if command.kind == CommandKind::Dialog && matches!(command.message, Msg::App(_)) && !self.app.remote.enabled {
                return Err(format!("'{}' ({id}) asks for a file in a window, and there is none here: give file_path, or use a command that takes a path (file.open, file.save)", command.label));
            }
            self.may_save(&messages, args)?;
            Ok(messages)
        })();
        match pressed {
            Err(why) => {
                call.answer(Err(why));
                Task::none()
            }
            Ok(messages) => {
                let file = args.get("file_path").is_some();
                let tasks: Vec<Task<Msg>> = messages.into_iter().map(|m| self.update(m)).collect();
                // a button that writes or reads the file it was given answers once that is done,
                // with what was written or read: the next command finds the file there
                match self.app.status {
                    crate::app::Status::Saving { .. } if file => self.app.remote.pending_save.push(call),
                    crate::app::Status::Loading { .. } if file => self.app.remote.pending_load.push(call),
                    _ => {
                        let now = self.commands().into_iter().find(|c| c.id == id).map(|c| told(&c));
                        call.answer(Ok(json!({ "pressed": now })));
                    }
                }
                Task::batch(tasks)
            }
        }
    }
}
