use super::*;

#[cfg(not(target_arch = "wasm32"))]
mod button;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use button::{every_button, Button};
#[cfg(not(target_arch = "wasm32"))]
mod files;
#[cfg(not(target_arch = "wasm32"))]
mod menus;
#[cfg(not(target_arch = "wasm32"))]
mod scroll;

impl Studio {
    /// The window's controls, as a remote client sees them (see [`crate::ui_control`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ui_controls(&self) -> Vec<openaec_ui::design::a11y::Found> {
        self.read(crate::ui_control::controls)
    }

    /// What `reader` finds in the window's view, open menus included.
    #[cfg(not(target_arch = "wasm32"))]
    fn read<'a, T>(&'a self, reader: impl FnOnce(iced::Element<'a, Msg>, iced::Size) -> T) -> T {
        self.reading.set(true);
        let view = self.view();
        self.reading.set(false);
        reader(view, self.layout_size())
    }

    /// Drags with the left button from one point of the window to another: the button goes down,
    /// the pointer moves in steps and the button comes up. What a widget sends goes on before the
    /// next step, as in the window. Gives what was sent.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn ui_drag(&mut self, from: iced::Point, to: iced::Point, size: iced::Size) -> (Vec<String>, Task<Msg>) {
        use iced::mouse::{Button, Cursor, Event};
        const STEPS: u16 = 6;
        let moves = (0..=STEPS).map(|k| from + (to - from) * (f32::from(k) / f32::from(STEPS)));
        let mut events: Vec<(iced::Point, Event)> = moves.map(|p| (p, Event::CursorMoved { position: p })).collect();
        // (with the button down the pointer is first where it was: what starts a pull from there)
        events.splice(1..1, [(from, Event::ButtonPressed(Button::Left)), (from, Event::CursorMoved { position: from })]);
        events.push((to, Event::ButtonReleased(Button::Left)));
        let mut renderer = crate::ui_control::renderer();
        let mut cache = iced_test::runtime::user_interface::Cache::default();
        let (mut said, mut tasks) = (Vec::new(), Vec::new());
        for (at, event) in events {
            let mut messages = Vec::new();
            let mut interface = iced_test::runtime::UserInterface::build(self.view(), size, cache, &mut renderer);
            let _ = interface.update(&[iced::Event::Mouse(event)], Cursor::Available(at), &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
            cache = interface.into_cache();
            // (a splitter that is pulled follows the pointer over the whole window)
            messages.extend(self.drag.as_ref().and_then(|_| super::update::splitter_pulled(&iced::Event::Mouse(event))));
            for message in messages {
                said.push(format!("{message:?}").chars().take(240).collect());
                tasks.push(self.update(message));
            }
        }
        (said, Task::batch(tasks))
    }

    /// A remote command on the window itself: `ui_controls` lists what it shows; `ui_press`
    /// clicks a control, `ui_type` types into a field and `ui_key` presses a key, through the
    /// widgets as a person's mouse and keyboard reach them. The messages they send go on as the
    /// window's would; with `dry_run` they are only told. Plug-ins are left to the person at the
    /// window: what is pressed here installs, switches on and starts none.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ui_command(&mut self, call: crate::remote::RemoteCall) -> Task<Msg> {
        let before = std::mem::replace(&mut self.pressed_from_outside, true);
        let task = self.pressed(call);
        self.pressed_from_outside = before;
        task
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn pressed(&mut self, call: crate::remote::RemoteCall) -> Task<Msg> {
        use crate::ui_control as ui;
        use serde_json::json;
        if call.cmd == "ui_button" {
            return self.button_command(call);
        }
        // the clicks are laid out at the window's size: asked for first when it is not known
        if !self.sized {
            self.sized = true;
            return iced::window::latest().and_then(iced::window::size).map(move |size| Msg::SizedFor(size, call.clone()));
        }
        let size = self.layout_size();
        if call.cmd == "ui_wheel" {
            let at = call.args["at"].as_array().filter(|v| v.len() == 2).and_then(|v| {
                Some(iced::Point::new(v[0].as_f64()? as f32, v[1].as_f64()? as f32))
            });
            let delta = call.args["steps"].as_f64().filter(|v| v.abs() <= 32.0 && *v != 0.0);
            let (Some(at), Some(y)) = (at.filter(|p| iced::Rectangle::with_size(size).contains(*p)), delta) else {
                call.answer(Err("Expected a window point and 1 to 32 wheel steps in either direction (fractions allowed)".into()));
                return Task::none();
            };
            let mut messages = Vec::new();
            {
                let mut renderer = ui::kept_renderer();
                let mut interface = iced_test::runtime::UserInterface::build(self.view(), size, Default::default(), &mut *renderer);
                let wheel = iced::mouse::Event::WheelScrolled { delta: iced::mouse::ScrollDelta::Lines { x: 0.0, y: y as f32 } };
                let _ = interface.update(&[iced::Event::Mouse(wheel)], iced::mouse::Cursor::Available(at), &mut *renderer, &mut iced_test::core::clipboard::Null, &mut messages);
            }
            let answered = !messages.is_empty();
            let start = std::time::Instant::now();
            // nothing that zooms or pans lies there: the list or panel under the point scrolls, in
            // the window itself (the copy above is made anew for each command)
            let scrolled = if answered { Task::none() } else { iced::advanced::widget::operate(scroll::Under::new(at, y as f32)).discard() };
            let tasks: Vec<_> = messages.into_iter().map(|m| self.update(m)).chain([scrolled]).collect();
            call.answer(Ok(json!({ "answered": answered, "update_ms": start.elapsed().as_secs_f64() * 1000.0 })));
            return Task::batch(tasks);
        }
        if call.cmd == "ui_press" && !call.args["to"].is_null() {
            let point = |key: &str| call.args[key].as_array().filter(|v| v.len() == 2).and_then(|v| Some(iced::Point::new(v[0].as_f64()? as f32, v[1].as_f64()? as f32)));
            let window = iced::Rectangle::with_size(size);
            let (Some(from), Some(to)) = (point("at").filter(|p| window.contains(*p)), point("to").filter(|p| window.contains(*p))) else {
                call.answer(Err("a drag goes from one point of the window, at, to another, to".into()));
                return Task::none();
            };
            let (said, tasks) = self.ui_drag(from, to, size);
            call.answer(Ok(json!({ "answered": !said.is_empty(), "messages": said })));
            return tasks;
        }
        let mut args = call.args.clone();
        if call.cmd == "ui_select" && args.is_object() {
            args["role"] = json!("ComboBox");
        }
        let unnamed = args.get("name").is_none() && args.get("index").is_none();
        let found = if unnamed && call.cmd == "ui_key" { Vec::new() } else { self.ui_controls() };
        let answer: Result<serde_json::Value, String> = match call.cmd.as_str() {
            "ui_controls" => {
                let filter = args.get("filter").and_then(|v| v.as_str()).map(str::to_lowercase);
                let all = args.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
                let list: Vec<serde_json::Value> = found
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| all || ui::is_control(f))
                    .filter(|(_, f)| filter.as_deref().is_none_or(|q| f.node.name.to_lowercase().contains(q) || format!("{:?}", f.node.role).to_lowercase() == q))
                    .map(|(k, f)| ui::describe(k, f))
                    .collect();
                let mut view = json!({ "size": [size.width, size.height], "product": self.product().key(), "count": list.len(), "controls": list });
                if args.get("texts").and_then(|v| v.as_bool()).unwrap_or(false) {
                    view["texts"] = self.read(ui::texts)
                        .into_iter()
                        .filter(|(t, _)| filter.as_deref().is_none_or(|q| t.to_lowercase().contains(q)))
                        .map(|(t, b)| json!({ "text": t, "bounds": [b.x.round(), b.y.round(), b.width.round(), b.height.round()] }))
                        .collect();
                }
                #[cfg(feature = "validator")]
                if self.product().of_the_validator() {
                    let s = &self.app.collab;
                    view["validator"] = json!({
                        "running": s.running, "reporting": s.report_job.is_some(),
                        "models": self.app.models.len(), "checked_models": s.checked.len(),
                        "ids": s.rules().map(|r| r.ids.iter().map(|p| crate::collab::rules::ids_name(p)).collect::<Vec<_>>()),
                        "notice": s.notice.as_ref().map(|(tone, msg)| json!({"tone": format!("{tone:?}"), "message": msg}))
                    });
                }
                Ok(view)
            }
            "ui_select" | "ui_press" | "ui_type" | "ui_key" => {
                let dry = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
                // a point of the window in place of a control: what lies there is clicked, named or not
                let point = args.get("at").and_then(|v| v.as_array()).filter(|a| a.len() == 2).and_then(|a| Some(iced::Point::new(a[0].as_f64()? as f32, a[1].as_f64()? as f32)));
                let target = if unnamed && (call.cmd == "ui_key" || point.is_some()) { None } else { Some(ui::find(&found, &args)) };
                // no control has the name, but the window shows it as text: a person clicks on that.
                // Below the end of a panel it is found on the window laid out tall enough to show it
                let tall = iced::Size::new(size.width, 6000.0);
                let mut read = None;
                if let (Some(Err(_)), "ui_press", Some(name), None) = (&target, call.cmd.as_str(), args["name"].as_str(), args.get("role")) {
                    let nth = args["nth"].as_u64().unwrap_or(0) as usize;
                    read = [size, tall].into_iter().find_map(|at| ui::find_text(&self.read(|view, _| ui::texts(view, at)), name, nth).map(|b| (at, b)));
                }
                let (target, by_text) = if read.is_some() { (None, true) } else { (target, false) };
                match target {
                    Some(Err(e)) => Err(e),
                    Some(Ok((_, f))) if f.node.state.disabled => Err(format!("'{}' is disabled", f.node.name)),
                    Some(Ok((index, item))) if call.cmd == "ui_select" || (call.cmd == "ui_press" && item.menu.is_some()) => {
                        match self.choose_menu(&found, index, &args) {
                            Ok((result, messages)) => {
                                let tasks: Vec<_> = messages.into_iter().map(|m| self.update(m)).collect();
                                call.answer(Ok(result));
                                return Task::batch(tasks);
                            }
                            Err(e) => Err(e),
                        }
                    }
                    _ if call.cmd == "ui_select" || args.get("option").is_some() || args.get("option_index").is_some() => Err("choose a menu by name or index".into()),
                    target => {
                        let what = match &target {
                            Some(Ok((k, f))) => ui::describe(*k, f),
                            _ if by_text => json!({ "text": args["name"] }),
                            _ => serde_json::Value::Null,
                        };
                        // the click, on a copy of the window laid out at `size`, on the control
                        // within `bounds`
                        let run = |size: iced::Size, bounds: Option<iced::Rectangle>| -> Vec<Msg> {
                            let mut renderer = ui::kept_renderer();
                            let mut interface = iced_test::runtime::UserInterface::build(self.view(), size, Default::default(), &mut *renderer);
                            let mut messages = Vec::new();
                            let at = bounds.and_then(|b| ui::aim(b, size)).or(point);
                            let cursor = at.map_or(iced::mouse::Cursor::Unavailable, iced::mouse::Cursor::Available);
                            let mut send = |events: Vec<iced::Event>| {
                                let _ = interface.update(&events, cursor, &mut *renderer, &mut iced_test::core::clipboard::Null, &mut messages);
                            };
                            if at.is_some() { send(iced_test::simulator::click().collect()); }
                        match call.cmd.as_str() {
                            "ui_type" => {
                                let text = args.get("text").and_then(|v| v.as_str()).unwrap_or_default();
                                let replace = args.get("replace").and_then(|v| v.as_bool()).unwrap_or(true);
                                // put in as one paste: the window is updated once, not for every
                                // character (each of which can make the model anew)
                                if replace && !text.is_empty() && !text.contains('\n') {
                                    let mut board = Pasted(text.to_owned());
                                    let mut pasted = Vec::new();
                                    let _ = interface.update(&paste_over(), cursor, &mut *renderer, &mut board, &mut pasted);
                                    if !pasted.is_empty() {
                                        messages.extend(pasted);
                                        return messages;
                                    }
                                }
                                let mut send = |events: Vec<iced::Event>| {
                                    let _ = interface.update(&events, cursor, &mut *renderer, &mut iced_test::core::clipboard::Null, &mut messages);
                                };
                                // a field's old text goes first
                                if replace {
                                    let old = target.as_ref().and_then(|t| t.as_ref().ok()).and_then(|(_, f)| f.node.value.as_ref()).map_or(64, |v| v.chars().count() + 2);
                                    for named in [iced::keyboard::key::Named::Backspace, iced::keyboard::key::Named::Delete] {
                                        for _ in 0..old {
                                            send(iced_test::simulator::tap_key(iced::keyboard::Key::Named(named), None).collect());
                                        }
                                    }
                                }
                                send(iced_test::simulator::typewrite(text).collect());
                            }
                            "ui_key" => {
                                let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("Enter");
                                let named = named_key(key);
                                let key = named.map_or_else(|| iced::keyboard::Key::Character(key.to_lowercase().into()), iced::keyboard::Key::Named);
                                send(iced_test::simulator::tap_key(key, None).collect());
                            }
                            _ => {}
                        }
                            messages
                        };
                        let first = match &target {
                            Some(Ok((_, f))) => Some(f.bounds),
                            _ => read.map(|(_, b)| b),
                        };
                        // An untargeted key goes to the live window. A fresh copy of the
                        // widget tree has no focused field and needlessly lays out the
                        // entire project for each digit. Explicit targets still receive
                        // the click and key through their own widgets.
                        let window_key = call.cmd == "ui_key" && target.is_none() && point.is_none();
                        // a control scrolled out of its list can lie under the status bar: what is drawn
                        // there is not clicked in its place
                        let covered = matches!(&target, Some(Ok((k, f))) if ui::covered(&found, *k, f, size));
                        let mut messages = if window_key || covered { Vec::new() } else { run(read.map_or(size, |(at, _)| at), first) };
                        // a control at the very edge of the window lies under the border the window
                        // is resized by: the click on it is not a pull at that border, and the
                        // control is clicked where it shows whole (see below)
                        if target.is_some() || by_text {
                            messages.retain(|m| !matches!(m, Msg::ResizeEdge(_)));
                        }
                        // a key no control took, with none named: the window's own key, as the
                        // keyboard sends it (a shortcut, a key of the Modeller, Tab)
                        if window_key {
                            use iced::keyboard::key::Named;
                            use iced::keyboard::{Key, Modifiers};
                            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("Enter");
                            let held = |name: &str| args.get(name).and_then(|v| v.as_bool()).unwrap_or(false);
                            let mut modifiers = Modifiers::empty();
                            modifiers.set(Modifiers::SHIFT, held("shift"));
                            modifiers.set(Modifiers::CTRL, held("ctrl"));
                            let named = named_key(key);
                            messages = match named {
                                Some(Named::Tab) => vec![Msg::Navigate(openaec_ui::keyboard::Navigation::Next)],
                                // Enter and Delete are also the app's own keys (its subscription), beside the
                                // shell's shortcuts
                                Some(Named::Enter) => vec![Msg::App(Message::MeasureFinish)],
                                Some(Named::Delete | Named::Backspace) => vec![Msg::App(Message::DeletePicked)],
                                Some(named) => vec![Msg::Key(openaec_ui::keyboard::KeyPress { key: Key::Named(named), modifiers })],
                                // a walking key is let go again at once: no key goes up after a typed one
                                None => std::iter::once(Msg::Key(openaec_ui::keyboard::KeyPress { key: Key::Character(key.to_lowercase().into()), modifiers }))
                                    .chain(key.chars().next().and_then(|c| Message::walk(c, false, false)).map(Msg::App))
                                    .collect(),
                            };
                        }
                        // (a key that does nothing in a field that shows does nothing there either)
                        let shows = !covered && first.is_some_and(|b| ui::aim(b, size).is_some());
                        // nothing answered: the control may lie past the end of the list it is in,
                        // out of view; the window is laid out tall enough to show it, and the same
                        // control (by its name and role, the same one of those) is clicked there
                        if messages.is_empty() && !(call.cmd == "ui_key" && shows) {
                            if let Some(Ok((k, f))) = &target {
                                let same = |g: &openaec_ui::design::a11y::Found| g.node.name == f.node.name && g.node.role == f.node.role;
                                let before = found[..*k].iter().filter(|g| same(g)).count();
                                let there = crate::ui_control::controls(self.view(), tall);
                                if let Some(g) = there.iter().filter(|g| same(g)).nth(before) {
                                    messages = run(tall, Some(g.bounds));
                                }
                            }
                        }
                        if let Some(path) = args.get("file_path") {
                            match files::choose(&mut messages, path, args["overwrite"].as_bool() == Some(true)) {
                                Ok(Some(schema)) if !dry => self.app.save_schema = schema,
                                Ok(_) => {}
                                Err(e) => {
                                    call.answer(Err(e));
                                    return Task::none();
                                }
                            }
                        }
                        let said: Vec<String> = messages.iter().map(|m| format!("{m:?}").chars().take(240).collect()).collect();
                        let answered = !messages.is_empty();
                        if dry {
                            Ok(json!({ "control": what, "messages": said, "answered": answered, "dry_run": true }))
                        } else if let Err(why) = self.may_save(&messages, &args) {
                            Err(why)
                        } else {
                            let tasks: Vec<Task<Msg>> = messages.into_iter().map(|m| self.update(m)).collect();
                            call.answer(Ok(json!({ "control": what, "messages": said, "answered": answered })));
                            return Task::batch(tasks);
                        }
                    }
                }
            }
            other => Err(format!("unknown command {other}")),
        };
        call.answer(answer);
        Task::none()
    }
}

/// A clipboard with one text on it, for `ui_type`; what a field copies is let go.
#[cfg(not(target_arch = "wasm32"))]
struct Pasted(String);

#[cfg(not(target_arch = "wasm32"))]
impl iced::advanced::Clipboard for Pasted {
    fn read(&self, _: iced::advanced::clipboard::Kind) -> Option<String> {
        Some(self.0.clone())
    }
    fn write(&mut self, _: iced::advanced::clipboard::Kind, _: String) {}
}

/// Ctrl+A and Ctrl+V, as the keyboard sends them: the clipboard's text in place of a field's own.
#[cfg(not(target_arch = "wasm32"))]
fn paste_over() -> Vec<iced::Event> {
    use iced::keyboard::{key, Event, Key, Location, Modifiers};
    let held = Modifiers::COMMAND;
    let press = |letter: &str, code: key::Code| {
        let (key, physical_key) = (Key::Character(letter.into()), key::Physical::Code(code));
        [
            Event::KeyPressed { key: key.clone(), modified_key: key.clone(), physical_key, location: Location::Standard, modifiers: held, text: None, repeat: false },
            Event::KeyReleased { key: key.clone(), modified_key: key, physical_key, location: Location::Standard, modifiers: held },
        ]
    };
    std::iter::once(Event::ModifiersChanged(held))
        .chain(press("a", key::Code::KeyA))
        .chain(press("v", key::Code::KeyV))
        .chain([Event::ModifiersChanged(Modifiers::empty())])
        .map(iced::Event::Keyboard)
        .collect()
}

/// A key typed by its name (`ui_key`): the keys that are no character, F1 to F12 among them.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) fn named_key(name: &str) -> Option<iced::keyboard::key::Named> {
    use iced::keyboard::key::Named;
    Some(match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => Named::Enter,
        "escape" | "esc" => Named::Escape,
        "tab" => Named::Tab,
        "space" | " " => Named::Space,
        "delete" | "del" => Named::Delete,
        "backspace" => Named::Backspace,
        "pageup" => Named::PageUp,
        "pagedown" => Named::PageDown,
        "f1" => Named::F1,
        "f2" => Named::F2,
        "f3" => Named::F3,
        "f4" => Named::F4,
        "f5" => Named::F5,
        "f6" => Named::F6,
        "f7" => Named::F7,
        "f8" => Named::F8,
        "f9" => Named::F9,
        "f10" => Named::F10,
        "f11" => Named::F11,
        "f12" => Named::F12,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::named_key;
    use iced::keyboard::key::Named;

    #[test]
    fn the_function_keys_are_named_keys_not_characters() {
        let expected = [Named::F1, Named::F2, Named::F3, Named::F4, Named::F5, Named::F6, Named::F7, Named::F8, Named::F9, Named::F10, Named::F11, Named::F12];
        for (k, named) in expected.into_iter().enumerate() {
            assert_eq!(named_key(&format!("F{}", k + 1)), Some(named));
            assert_eq!(named_key(&format!("f{}", k + 1)), Some(named));
        }
        assert_eq!(named_key("PageDown"), Some(Named::PageDown));
        // the space bar repeats the last command of the Modeller: it is a named key, not a character
        assert_eq!((named_key("space"), named_key("Space"), named_key(" ")), (Some(Named::Space), Some(Named::Space), Some(Named::Space)));
        // a letter or a digit is a character, and F13 is none of the keys
        assert_eq!((named_key("w"), named_key("3"), named_key("F13")), (None, None, None));
    }
}
