//! The commands of Structural Analysis.

use super::*;

impl Studio {
    /// Structural Analysis: the internal forces, the deformed shape, reactions and loads.
    pub(super) fn analysis_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        {
            use crate::structural::diagrams::{Change, Force};
            let doc = app.model.as_ref().and_then(|m| m.structural.first()).map(|p| p.doc.clone());
            let results = doc.as_ref().and_then(|d| d.results.get(app.analysis.set)).and_then(|r| r.inline.as_ref());
            let (forces, moved, held) = (results.is_some_and(|r| r.member_forces.is_some()), results.is_some_and(|r| r.node_displacements.is_some()), results.is_some_and(|r| r.reactions.is_some()));
            let (cases, sets) = doc.as_ref().map_or((0, 0), |d| (d.load_cases.len(), d.results.len()));
            let named = [
                (Force::N, "analysis.n", l.text("Normaalkracht N", "Axial force N")),
                (Force::Vy, "analysis.vy", l.text("Dwarskracht Vy", "Shear force Vy")),
                (Force::Vz, "analysis.vz", l.text("Dwarskracht Vz", "Shear force Vz")),
                (Force::Mx, "analysis.mx", l.text("Wringing Mx", "Torsion Mx")),
                (Force::My, "analysis.my", l.text("Moment My", "Moment My")),
                (Force::Mz, "analysis.mz", l.text("Moment Mz", "Moment Mz")),
            ];
            for (force, id, label) in named {
                list.push(Command::new(id, label, go(Message::Analysis(Change::Force(force)))).icon(small("measure.perimeter"), large("measure.perimeter")).mode(app.analysis.force == Some(force)).enabled(forces).detail(l.text("Tekent deze snedekracht langs elke staaf, met de grootste waarde erbij.", "Draws this internal force along every member, with its largest value.")));
            }
            let mut add = |id: &'static str, label: &'static str, icon: &'static str, change: Change, on: bool, enabled: bool, detail: &'static str| {
                list.push(Command::new(id, label, go(Message::Analysis(change))).icon(small(icon), large(icon)).mode(on).enabled(enabled).detail(detail));
            };
            add("analysis.deformed", l.text("Vervorming", "Deformed shape"), "transform.flip-vertical", Change::Deformed, app.analysis.deformed, moved, l.text("Tekent de staven tussen hun verplaatste knopen, vergroot.", "Draws the members between their displaced nodes, enlarged."));
            add("analysis.reactions", l.text("Reacties", "Reactions"), "section.plane-z", Change::Reactions, app.analysis.reactions, held, l.text("Tekent bij elke oplegging de kracht op de constructie.", "Draws at every support the force on the structure."));
            add("analysis.supports", l.text("Opleggingen", "Supports"), "section.plane-z", Change::Supports, app.analysis.supports, loaded, l.text("Tekent bij elke oplegging haar symbool en bij elk scharnierend staafeinde een cirkel.", "Draws a symbol at every support and a circle at every released member end."));
            add("analysis.loads", l.text("Belastingen", "Loads"), "file.import", Change::Loads, app.analysis.loads.is_some(), cases > 0, l.text("Tekent de belastingen van een belastinggeval als pijlen.", "Draws the loads of a load case as arrows."));
            add("analysis.case-next", l.text("Volgend geval", "Next case"), "page.next", Change::Case(true), false, cases > 1, l.text("Toont de belastingen van het volgende belastinggeval.", "Shows the loads of the next load case."));
            add("analysis.case-previous", l.text("Vorig geval", "Previous case"), "page.previous", Change::Case(false), false, cases > 1, l.text("Toont de belastingen van het vorige belastinggeval.", "Shows the loads of the previous load case."));
            add("analysis.set-next", l.text("Volgend resultaat", "Next result set"), "page.next", Change::Set(true), false, sets > 1, l.text("Toont de resultaten van het volgende belastinggeval of de volgende combinatie.", "Shows the results of the next load case or combination."));
            add("analysis.set-previous", l.text("Vorig resultaat", "Previous result set"), "page.previous", Change::Set(false), false, sets > 1, l.text("Toont de resultaten van het vorige belastinggeval of de vorige combinatie.", "Shows the results of the previous load case or combination."));
            add("analysis.larger", l.text("Groter", "Larger"), "view.zoom-in", Change::Scale(true), false, loaded, l.text("Tekent de lijnen en pijlen groter.", "Draws the diagrams and arrows larger."));
            add("analysis.smaller", l.text("Kleiner", "Smaller"), "view.zoom-out", Change::Scale(false), false, loaded, l.text("Tekent de lijnen en pijlen kleiner.", "Draws the diagrams and arrows smaller."));
        }
    }

    /// Which field of a simulation file colours its mesh, at which time step.
    pub(super) fn field_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        {
            use crate::app::fields::FieldChange as F;
            let fields = app.shown_fields();
            let (channels, steps) = fields.as_ref().map_or((0, 0), |f| (f.channels.len(), f.steps.len()));
            let ways = [
                ("field.next", F::NextChannel(true), l.text("Volgend veld", "Next field"), "page.next", channels > 0, l.text("Kleurt het net naar het volgende veld van het bestand, zoals een temperatuur of een verplaatsing.", "Colours the mesh by the file's next field, such as a temperature or a displacement.")),
                ("field.previous", F::NextChannel(false), l.text("Vorig veld", "Previous field"), "page.previous", channels > 0, l.text("Kleurt het net naar het vorige veld van het bestand.", "Colours the mesh by the file's previous field.")),
                ("field.step-next", F::NextStep(true), l.text("Volgende stap", "Next step"), "page.next", steps > 1, l.text("Toont de waarden van de volgende tijdstap.", "Shows the values of the next time step.")),
                ("field.step-previous", F::NextStep(false), l.text("Vorige stap", "Previous step"), "page.previous", steps > 1, l.text("Toont de waarden van de vorige tijdstap.", "Shows the values of the previous time step.")),
            ];
            for (id, change, label, icon, enabled, detail) in ways {
                list.push(Command::new(id, label, go(Message::Field(change))).icon(small(icon), large(icon)).enabled(enabled).detail(detail));
            }
        }
    }
}
