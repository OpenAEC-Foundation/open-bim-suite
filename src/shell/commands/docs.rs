//! The commands of Docs and FM.

use super::*;

impl Studio {
    /// Docs and FM: the project folder, and the readings of sensors.
    pub(super) fn docs_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        list.extend([
            // Docs: the project folder, and opening and linking the picked document
            Command::new("docs.folder", l.text("Projectmap", "Project folder"), go(Message::Docs(crate::app::DocsMessage::Choose))).icon(small("project.folder"), large("project.folder")),
            // FM: readings read from a CSV file, and the model coloured by the temperatures (or off)
            Command::new("fm.import", l.text("CSV inlezen", "Read CSV"), go(Message::Fm(crate::app::fm::Event::Import))).icon(small("file.import"), large("file.import")),
            Command::new(
                "fm.colour",
                l.text("Kleuren op meetwaarde", "Colour by reading"),
                go(Message::Fm(crate::app::fm::Event::Show(if app.fm.shown.is_some() { None } else { Some(crate::app::fm::SensorKind::Temperature) }))),
            )
            .icon(small("theme.light"), large("theme.light"))
            .toggle(app.fm.shown.is_some()),
        ]);
    }

    /// Docs: what is done with the document picked.
    pub(super) fn document_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("docs.refresh", l.text("Vernieuwen", "Refresh"), go(Message::Docs(crate::app::DocsMessage::Refresh)))
                .icon(small("view.reset-camera"), large("view.reset-camera"))
                .enabled(app.docs.folder.is_some()),
            Command::new("docs.leave", l.text("Loslaten", "Let go"), go(Message::Docs(crate::app::DocsMessage::Leave)))
                .icon(small("edit.clear-all"), large("edit.clear-all"))
                .enabled(app.docs.folder.is_some()),
            Command::new("docs.open", l.text("Openen in de suite", "Open in the suite"), go(Message::Docs(crate::app::DocsMessage::OpenModel { add: false })))
                .icon(small("file.open"), large("file.open"))
                .enabled(app.docs_reads_picked()),
            Command::new("docs.open-outside", l.text("Openen in programma", "Open in its program"), go(Message::Docs(crate::app::DocsMessage::OpenOutside)))
                .icon(small("file.import"), large("file.import"))
                .enabled(app.docs_picked().is_some()),
            Command::new("docs.reveal", l.text("Tonen in map", "Show in folder"), go(Message::Docs(crate::app::DocsMessage::Reveal)))
                .icon(small("panel.left"), large("panel.left"))
                .enabled(app.docs_picked().is_some()),
            Command::new("docs.save", l.text("Model opslaan in projectmap", "Save model in project folder"), go(Message::Docs(crate::app::DocsMessage::Save)))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(app.docs_save_target().is_some()),
            Command::new("docs.link", l.text("Koppelen aan selectie", "Link to selection"), go(Message::Docs(crate::app::DocsMessage::Link)))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.docs_can_link()),
        ]);
    }
}
