//! Keys: what the longer messages of [`Studio::update`] do.

use super::*;

impl Studio {
    pub(super) fn on_key(&mut self, press: KeyPress) -> Task<Msg> {
        use iced::keyboard::{key::Named, Key};
        if press.key == Key::Named(Named::Escape) {
            if let Some(first) = self.keys.pending() {
                self.keys.clear();
                // These commands have already started while their second
                // letter is still possible. One Escape must cancel them.
                let trim = first == 't' && self.app.modeller.sketch.is_some();
                let grab = self.keys.is_alone(first, crate::app::modeller::keys::ModelKey::Grab) && (self.app.modeller.grab.is_some() || self.app.edit_follows_cursor()
                    || self.app.modeller.grid_edit.as_ref().is_some_and(|e| e.moving.is_some()));
                if !trim && !grab { return Task::none(); }
            }
            if self.dialog.is_some() {
                return self.update(Msg::Dialog(None));
            }
            if self.backstage {
                self.backstage = false;
                return Task::none();
            }
            return self.update(Msg::App(Message::Escape));
        }
        // in the Modeller the functions that are no command of the ribbon and have a named key
        // (F3 the snaps of objects, F8 Ortho, F10 Polar tracking, PageUp and PageDown the
        // levels); the space bar runs the last command again once none is running
        if self.dialog.is_none() && !self.backstage && self.product() == Product::Modeller && !press.modifiers.control() && !press.modifiers.alt() {
            match &press.key {
                Key::Named(Named::Space) if self.app.modeller.edit.is_none() && self.app.modeller.sketch.is_none() => {
                    self.keys.clear();
                    return self.update(Msg::App(Message::RepeatCommand));
                }
                _ => {}
            }
        }
        if self.dialog.is_none() && !self.backstage && self.product() == Product::Modeller && matches!(press.key, Key::Named(_)) {
            let busy = self.app.modeller.edit.is_some() || self.app.modeller.sketch.is_some() || self.app.modeller.grab.is_some() || self.app.moving_imported();
            // (the level worked on stays while something is being edited)
            if let Some(id) = self.own_key(&press).filter(|id| !busy || !id.starts_with("key.level")) {
                return self.run_key(id);
            }
        }
        // WT lays two views beside each other outside the Modeller too, where W alone walks
        if let (Key::Character(c), Some(at)) = (&press.key, self.walked.take()) {
            if c.eq_ignore_ascii_case("t") && press.modifiers.is_empty() && at.elapsed() <= crate::app::modeller::keys::WINDOW && self.has_pair("view.tile", "wt") {
                self.keys.clear();
                let _ = self.update(Msg::App(Message::WalkStop));
                return self.run_key("view.tile");
            }
        }
        // W, A, S and D walk through the model in the 3D view, Q and E go down and up,
        // running with Shift (`app::walk`): outside the Modeller whenever the 3D view
        // shows, and in the Modeller, whose letters are its tools, while the right button
        // looks around
        if self.dialog.is_none() && !self.backstage && !press.modifiers.control() && !press.modifiers.alt() {
            if let Key::Character(c) = &press.key {
                let walks = self.app.can_walk() && self.app.key_navigation != KeyNavigation::Off && (self.app.looking() || !matches!(self.product(), Product::Modeller | Product::Docs | Product::Library | Product::Planner | Product::Geotechnics | Product::Calc | Product::Fem | Product::CalcSheet | Product::Energy | Product::PilePlan | Product::Pdf));
                self.walked = (walks && c.eq_ignore_ascii_case("w")).then(Instant::now);
                if let Some(walk) = c.chars().next().filter(|_| walks).and_then(|c| Message::walk(c, true, press.modifiers.shift())) {
                    self.keys.clear();
                    return self.update(Msg::App(walk));
                }
            }
        }
        // in edit mode G, X, Y, Z and A are its own keys
        // while elements are grabbed (G), X, Y and Z hold the move and digits type its distance
        let grabbing = self.app.modeller.grab.is_some() || self.app.moving_imported();
        if self.dialog.is_none() && grabbing && !press.modifiers.control() && !press.modifiers.alt() {
            // the second letter of a pair right after the G that grabbed (GR, the grid tool): what
            // was grabbed goes back where it was
            if let Key::Character(c) = &press.key {
                if let Some(c) = c.chars().next().filter(|c| self.keys.completes(*c)) {
                    if let [step] = self.keys.steps(c, Instant::now())[..] {
                        if self.app.modeller.grab.is_some() {
                            self.app.drop_grab();
                        }
                        return self.key_step(step);
                    }
                }
            }
            if let Key::Character(c) = &press.key {
                if let Some(c) = c.chars().next().filter(|c| "xyzXYZ".contains(*c) || crate::app::modeller::typed_move::DIGITS.contains(*c)) {
                    self.keys.clear();
                    return self.update(Msg::App(Message::EditKey(c)));
                }
            }
        }
        if self.dialog.is_none() && !press.modifiers.control() && !press.modifiers.alt()
            && (self.app.profile_moving() || self.app.modeller.grid_edit.as_ref().is_some_and(|e| e.moving.is_some())) {
            if let Key::Character(c) = &press.key {
                self.keys.clear();
                if let Some(c) = c.chars().next() { return self.update(Msg::App(Message::EditKey(c))); }
            }
        }
        // and in a sketch its tools are two letters (LI, TR ...): the first waits in the sketch
        // for the second, and H alone is the slope of a roof's line
        let sketching = self.app.modeller.sketch.is_some();
        if self.dialog.is_none() && sketching && !press.modifiers.control() && !press.modifiers.alt() {
            self.keys.clear();
            if let Key::Character(c) = &press.key {
                let waiting = self.app.modeller.sketch.as_ref().is_some_and(|s| s.pending.is_some());
                if let Some(c) = c.chars().next().filter(|c| c.is_ascii_alphabetic() && (waiting || self.app.sketch_pairs().iter().any(|(p, _)| p.starts_with(c.to_ascii_lowercase())) || c.eq_ignore_ascii_case(&'h') || c.eq_ignore_ascii_case(&'g'))) {
                    return self.update(Msg::App(Message::EditKey(c)));
                }
            }
        }
        // with an end of a wall picked by a click only its move is a key of its own: any other
        // letter lets it go and is what it always is
        if self.dialog.is_none() && !press.modifiers.control() && !press.modifiers.alt() && matches!(&press.key, Key::Character(c) if c.chars().all(|c| c.is_ascii_alphabetic() && !"gmvGMV".contains(c))) {
            self.app.leave_ends();
        }
        if self.dialog.is_none() && self.app.modeller.edit.is_some() && !press.modifiers.control() && !press.modifiers.alt() {
            if let Key::Character(c) = &press.key {
                // and while a point is grabbed, the digits of a typed distance
                let grabbed = self.app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_some());
                let mesh = self.app.editing_mesh();
                if (mesh || self.app.points_picked()) && !grabbed {
                    use crate::app::modeller::keys::ModelKey;
                    if c.eq_ignore_ascii_case("m") {
                        self.keys.clear();
                        self.keys.steps('m', Instant::now());
                        return Task::none();
                    }
                    if c.eq_ignore_ascii_case("v") && self.keys.pending() == Some('m')
                        && self.keys.press('v', Instant::now()).contains(&ModelKey::Move) {
                        return self.update(Msg::App(Message::ModelKey(ModelKey::Move, self.l())));
                    }
                    self.keys.clear();
                }
                if let Some(c) = c.chars().next().filter(|c| (mesh && "123".contains(*c)) || "gxyzaGXYZA".contains(*c) || (grabbed && crate::app::modeller::typed_move::DIGITS.contains(*c))) {
                    return self.update(Msg::App(Message::EditKey(c)));
                }
            }
        }
        // in the Modeller a plain letter is a key of its own (see `app::modeller::keys`),
        // and PageUp / PageDown step through the levels
        // (not in edit mode, whose own keys came before; its other letters stay the app's)
        if self.dialog.is_none() && !self.backstage && self.product() == Product::Modeller && self.app.modeller.edit.is_none() && !sketching && !grabbing && !press.modifiers.control() && !press.modifiers.alt() {
            use crate::app::modeller::keys::Step;
            // while a tool draws, digits type the length of what it draws
            if let Key::Character(c) = &press.key {
                if let Some(c) = c.chars().next().filter(|c| !c.is_ascii_alphabetic() && self.app.tool_drawing()) {
                    if !press.modifiers.shift() || "*+()<".contains(c) {
                        return self.update(Msg::App(Message::ToolDigit(c)));
                    }
                }
            }
            // X, Y and Z are the axis something is turned about
            if let Key::Character(c) = &press.key {
                if !press.modifiers.shift() && ["x", "y", "z"].contains(&c.to_ascii_lowercase().as_str()) && self.app.turns_in_3d() {
                    return self.update(Msg::App(Message::ToolAxis(c.chars().next().unwrap())));
                }
            }
            // X and Y hold the line being drawn to an axis, as in the grab
            if let Key::Character(c) = &press.key {
                if !press.modifiers.shift() && (c.eq_ignore_ascii_case("x") || c.eq_ignore_ascii_case("y")) && self.app.tool_drawing() {
                    return self.update(Msg::App(Message::ToolAxis(c.chars().next().unwrap())));
                }
            }
            // a letter with Shift has functions of its own (Shift+C takes the 3D cursor home,
            // Shift+H shows everything again); without one it is the letter
            if press.modifiers.shift() && matches!(press.key, Key::Character(_)) {
                if let Some(id) = self.own_key(&press) {
                    return self.run_key(id);
                }
                if let Some(message) = self.find_key(&press.key, press.modifiers) {
                    return self.update(message);
                }
            }
            let steps: Option<Vec<Step>> = match &press.key {
                Key::Character(c) => c.chars().next().filter(|c| c.is_ascii_alphabetic()).map(|c| self.keys.steps(c, Instant::now())),
                _ => None,
            };
            if let Some(steps) = steps {
                let tasks: Vec<Task<Msg>> = steps.into_iter().map(|step| self.key_step(step)).collect();
                return Task::batch(tasks);
            }
        }
        // outside the Modeller two letters count when the user made a pair
        if self.dialog.is_none() && !self.backstage && self.product() != Product::Modeller && press.modifiers.is_empty() && self.has_app_pairs() {
            if let Some(c) = matches!(&press.key, Key::Character(_)).then(|| match &press.key { Key::Character(c) => c.chars().next(), _ => None }).flatten().filter(char::is_ascii_alphabetic) {
                let tasks: Vec<Task<Msg>> = self.keys.steps(c, Instant::now()).into_iter().map(|step| self.key_step(step)).collect();
                return Task::batch(tasks);
            }
        }
        if self.dialog.is_none() {
            // the functions of the Modeller without a command, with Ctrl or Alt
            if let Some(id) = Some(self.product()).filter(|p| *p == Product::Modeller && !self.backstage).and_then(|_| self.own_key(&press)).filter(|id| !id.starts_with("key.level")) {
                return self.run_key(id);
            }
            if let Some(message) = self.find_key(&press.key, press.modifiers) {
                return self.update(message);
            }
        }
        Task::none()
    }
}
