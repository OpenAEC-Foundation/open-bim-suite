//! The commands of the Validator.

use super::*;

impl Studio {
    /// Through the clashes with the keys: the next and the one before, accept, reject, issue
    /// (the Validator's, which the web build leaves out).
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub(super) fn clash_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let key = |c: char| Shortcut { key: ShortcutKey::Char(c), ctrl: false, shift: false, alt: false };
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("clash.next", l.text("Volgende clash", "Next clash"), go(Message::Collab(crate::app::collab::Event::Step(1)))).shortcut(key('j')).enabled(!app.collab.clashes.is_empty()),
            Command::new("clash.previous", l.text("Vorige clash", "Previous clash"), go(Message::Collab(crate::app::collab::Event::Step(-1)))).shortcut(key('k')).enabled(!app.collab.clashes.is_empty()),
            Command::new("clash.accept", l.text("Clash akkoord", "Accept clash"), go(Message::Collab(crate::app::collab::Event::DecidePicked(crate::app::collab::Decision::Accepted))))
                .shortcut(key('y'))
                .enabled(app.collab.clash.is_some() || app.collab.open_group.is_some()),
            Command::new("clash.reject", l.text("Clash afwijzen", "Reject clash"), go(Message::Collab(crate::app::collab::Event::DecidePicked(crate::app::collab::Decision::Rejected))))
                .shortcut(key('r'))
                .enabled(app.collab.clash.is_some() || app.collab.open_group.is_some()),
            Command::new("clash.issue", l.text("Issue van clash", "Issue of clash"), go(Message::Collab(crate::app::collab::Event::IssueFromPicked)))
                .shortcut(key('t'))
                .enabled(app.collab.clash.is_some() || app.collab.open_group.is_some()),
        ]);
    }

    /// The Validator's commands: issues, checks, clashes and the rule set.
    pub(super) fn validator_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        let app = &self.app;
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        let go = |m: Message| Msg::App(m);
        for planned in PLANNED {
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            let (message, ready, mode) = (planned.event(&app.collab).map(|e| go(Message::Collab(e))), planned.enabled(&app.collab), planned.mode(&app.collab));
            // optimizing works on a model of IFC on disk: the one open or the one picked
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            let ready = ready && (planned.id != "collaborate.optimize" || app.optimizer_source().is_some());
            #[cfg(not(all(feature = "validator", not(target_arch = "wasm32"))))]
            let (message, ready, mode): (Option<Msg>, bool, Option<bool>) = (None, false, None);
            let mut command = Command::new(planned.id, planned.label(l), message.clone().unwrap_or(Msg::Dialog(None))).icon(small(planned.icon), large(planned.icon)).enabled(message.is_some() && ready).detail(planned.detail(l));
            // a command that switches something shows whether it is on
            if let Some(on) = mode {
                command = command.mode(on);
            }
            list.push(command);
        }
    }
}
