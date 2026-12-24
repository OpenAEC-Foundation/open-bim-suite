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

impl Studio {
    /// A click on Save writes the open file, which an agent may do only in the folder it is given.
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
                let tasks: Vec<Task<Msg>> = messages.into_iter().map(|m| self.update(m)).collect();
                let now = self.commands().into_iter().find(|c| c.id == id).map(|c| told(&c));
                call.answer(Ok(json!({ "pressed": now })));
                Task::batch(tasks)
            }
        }
    }
}
