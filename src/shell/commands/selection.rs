//! The commands on the selection and the section.

use super::*;

impl Studio {
    /// The section box and the section plane.
    pub(super) fn section_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("section.box", l.text("Doorsnedebox", "Section box"), go(Message::ToggleSection)).icon(small("section.box"), large("section.box")).toggle(app.section_on).enabled(loaded),
            Command::new("section.plane", l.text("Doorsnedevlak", "Section plane"), go(Message::TogglePlane))
                .icon(small("section.plane-z"), large("section.plane-z"))
                .toggle(app.plane.is_some() || app.plane_picking)
                .enabled(loaded),
            Command::new("section.flip", l.text("Omdraaien", "Flip"), go(Message::FlipPlane)).icon(small("transform.mirror"), large("transform.mirror")).enabled(app.plane.is_some()),
        ]);
    }

    /// Undo and redo, and what is done with the elements selected: select more, hide, isolate.
    pub(super) fn selection_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let key = |c: char| Shortcut { key: ShortcutKey::Char(c), ctrl: false, shift: false, alt: false };
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("edit.undo", l.text("Ongedaan maken", "Undo"), go(Message::Undo)).icon(small("edit.undo"), large("edit.undo")).shortcut(Shortcut::ctrl('z')).enabled(app.can_undo()),
            Command::new("edit.redo", l.text("Opnieuw", "Redo"), go(Message::Redo)).icon(small("edit.redo"), large("edit.redo")).shortcut(Shortcut::ctrl('y')).enabled(app.can_redo()),
            Command::new("selection.layer", l.text("Laag selecteren", "Select layer"), go(Message::SelectLayerOfSelection))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .enabled(!app.sel.is_empty()),
            Command::new("selection.instances", l.text("Alle exemplaren selecteren", "Select all instances"), go(Message::ContextMenu(crate::app::MenuItem::SelectInstances)))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .detail(l.text("Selecteert alle elementen van hetzelfde type als wat geselecteerd is, in het hele project: alle deuren van dit deurtype, alle wanden van dit wandtype.", "Selects every element of the same type as what is selected, in the entire project: all doors of this door type, all walls of this wall type."))
                .enabled(app.instance_key().is_some()),
            Command::new("selection.instances-view", l.text("Exemplaren in aanzicht", "Instances in view"), go(Message::ContextMenu(crate::app::MenuItem::SelectInstancesInView)))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .detail(l.text("Selecteert alle elementen van hetzelfde type die het aanzicht nu toont.", "Selects every element of the same type that the view shows now."))
                .enabled(app.instance_key().is_some()),
            Command::new("frames.select", l.text("Kozijnen selecteren", "Select frames"), go(Message::SelectFrames))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .enabled(app.model.is_some()),
            Command::new("frames.take-over", l.text("Kozijnen overnemen", "Take frames over"), go(Message::TakeFramesOver))
                .icon(small("object.show"), large("object.show"))
                .enabled(app.model.is_some()),
            Command::new("object.hide", l.text("Verbergen", "Hide"), go(Message::HideSelection))
                .icon(small("object.hide"), large("object.hide"))
                .shortcut(key('h'))
                .enabled(app.has_selection()),
            Command::new("object.isolate", l.text("Isoleren", "Isolate"), go(Message::IsolateSelection))
                .icon(small("object.show"), large("object.show"))
                .shortcut(key('i'))
                .enabled(app.has_selection()),
            Command::new("object.show-all", l.text("Alles tonen", "Show all"), go(Message::ShowAllElements))
                .icon(small("object.show"), large("object.show"))
                .shortcut(Shortcut::ctrl_shift('h'))
                .enabled(!app.hidden.is_empty()),
            Command::new("object.reveal-hidden", l.text("Verborgen elementen tonen", "Reveal hidden elements"), go(Message::ToggleRevealHidden))
                .icon(small("object.show"), large("object.show"))
                .detail(l.text("Toont wat verborgen is in magenta en de rest vervaagd, zodat je ziet wat het aanzicht weglaat. Selecteer een verborgen element en kies Zichtbaar maken om het terug te halen.", "Shows what is hidden in magenta and the rest faint, so you see what the view leaves out. Select a hidden element and choose Unhide to bring it back."))
                .toggle(app.reveal_hidden)
                .enabled(loaded),
            Command::new("object.unhide", l.text("Zichtbaar maken", "Unhide"), go(Message::UnhideSelection))
                .icon(small("object.show"), large("object.show"))
                .detail(l.text("Haalt de geselecteerde verborgen elementen terug in het aanzicht.", "Brings the selected hidden elements back into the view."))
                .enabled(app.selection_hidden()),
        ]);
    }

    /// The section box around the selection, its fill, and all of it reset.
    pub(super) fn section_range_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("section.selection", l.text("Om selectie", "To selection"), go(Message::SectionToSelection))
                .icon(small("section.fit-selection"), large("section.fit-selection"))
                .enabled(!app.selection.is_empty()),
            Command::new("section.fill", l.text("Snijvlak vullen", "Fill cut"), go(Message::ToggleSectionFill))
                .icon(small("section.clear"), large("section.clear"))
                .toggle(app.section_fill)
                .enabled(app.section_on || app.plane.is_some()),
            Command::new("section.reset", l.text("Herstellen", "Reset"), go(Message::ResetSection))
                .icon(small("section.reset-box"), large("section.reset-box"))
                .enabled(app.section_on || app.plane.is_some()),
        ]);
    }
}
