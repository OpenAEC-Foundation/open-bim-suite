//! The commands on files.

use super::*;
use crate::ui::host_io;

impl Studio {
    /// The project's files: new, open, add, save and export, and what is made of the model as a
    /// picture or a film.
    pub(super) fn file_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        list.extend([
            // an empty project to model in, with a first level; beside a model it opens in a tab of its own
            Command::new("file.new", l.text("Nieuw", "New"), go(Message::NewModel(l.text("Niveau 0", "Level 0")))).icon(small("file.new"), large("file.new")).shortcut(Shortcut::ctrl('n')),
            Command::new("file.open", l.text("Openen…", "Open…"), go(Message::OpenDialog)).icon(small("file.open"), large("file.open")).shortcut(Shortcut::ctrl('o')).dialog(),
            // a model kept as a folder: a Tekla model folder, an Allplan project
            Command::new("file.open-folder", l.text("Map openen…", "Open folder…"), go(Message::OpenFolderDialog)).icon(small("file.open"), large("file.open")).dialog(),
            Command::new("file.add", l.text("Toevoegen…", "Add…"), go(Message::AddDialog))
                .icon(small("file.import"), large("file.import"))
                .shortcut(Shortcut::ctrl_shift('o'))
                .dialog(),
            Command::new("file.save", l.text("Opslaan", "Save"), go(Message::Save))
                .icon(small("file.save-as"), large("file.save-as"))
                .shortcut(Shortcut::ctrl('s'))
                .enabled(loaded && host_io::may_save()),
            Command::new("file.save-as", if app.models.len() > 1 { l.text("Opslaan als samengevoegd model…", "Save as merged model…") } else { l.text("Opslaan als…", "Save as…") }, go(Message::SaveDialog))
                .icon(small("file.save-as"), large("file.save-as"))
                .shortcut(Shortcut::ctrl_shift('s'))
                .enabled(loaded && host_io::may_save())
                .detail(if app.models.len() > 1 { l.text("Schrijft alle modellen als één model; de bronmodellen blijven alleen herkenbaar aan de eigenschap SourceModel van elk element", "Writes all models as one model; the source models stay known only by the SourceModel property of each element") } else { "" })
                .dialog(),
            Command::new("file.save-project", if app.models.len() > 1 { l.text("Opslaan als federatief project…", "Save as federated project…") } else { l.text("Project opslaan…", "Save project…") }, go(Message::SaveProjectDialog))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded && host_io::may_save())
                .detail(l.text("Houdt elk bronmodel apart: het projectbestand noemt de bestanden en bewaart plaats, zichtbaarheid, discipline, regels en kaarten, en kopieert niets", "Keeps every source model apart: the project file names the files and keeps their place, visibility, discipline, rules and cards, and copies nothing"))
                .dialog(),
            Command::new("file.render", l.text("Renderen…", "Render…"), go(Message::RenderDialog))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded && cfg!(not(target_arch = "wasm32")))
                .detail(l.text("Schrijft een afbeelding van het model zoals het beeld het toont (Blender rendert hem)", "Writes an image of the model as the view shows it (Blender renders it)"))
                .dialog(),
            Command::new("file.build-film", l.text("Bouwfilm…", "Build film…"), go(Message::BuildFilmDialog))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded && cfg!(not(target_arch = "wasm32")))
                .detail(l.text("Schrijft een film waarin het model wordt opgebouwd (Blender rendert hem)", "Writes a film in which the model is built up (Blender renders it)"))
                .dialog(),
            Command::new("agents.show", l.text("Agents tonen", "Show agents"), go(Message::Crew(crate::app::common::crew::CrewMessage::Toggle)))
                .icon(small("view.saved"), large("view.saved"))
                .detail(l.text("Wat een AI via MCP maakt, zie je agents met naam en kleur in de 3D-weergave, de plattegronden en de tekenbladen neerzetten; Esc zet alles er in een keer", "What an AI makes over MCP is put in place by agents with a name and a colour, in the 3D view, the floor plans and the sheets; Esc puts it all there at once"))
                .toggle(app.crew.on),
            Command::new("agents.play", l.text("Agents laten bouwen", "Let agents build"), go(Message::Crew(crate::app::common::crew::CrewMessage::Play)))
                .icon(small("view.saved"), large("view.saved"))
                .enabled(loaded)
                .detail(l.text("Tien agents bouwen het project nog eens voor je op: het model, de maatlijnen en de tekenbladen", "Ten agents build the project once more for you: the model, the dimensions and the sheets")),
            Command::new("agents.film", l.text("Film van agents…", "Film of agents…"), go(Message::Crew(crate::app::common::crew::CrewMessage::FilmDialog)))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded && cfg!(not(target_arch = "wasm32")))
                .detail(l.text("Schrijft een video (MP4) waarin tien agents het project opbouwen; ffmpeg moet geïnstalleerd zijn", "Writes a video (MP4) in which ten agents build the project; ffmpeg has to be installed"))
                .dialog(),
            Command::new("file.export-step", l.text("Exporteren als STEP…", "Export STEP…"), go(Message::ExportStep))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(self.product() == Product::Modeller && !self.app.modeller.model.is_empty() && host_io::may_export())
                .detail(l.text("Schrijft de gemodelleerde elementen als exacte solids voor CAD: ronde kolommen en gebogen randen als echte cilinders en bogen", "Writes the modelled elements as exact solids for CAD: round columns and bowed edges as true cylinders and arcs"))
                .dialog(),
            Command::new("file.export-analysis", l.text("Rekenmodel exporteren…", "Export the analysis model…"), go(Message::ExportAnalysis))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(self.product() == Product::Modeller && !self.app.modeller.model.is_empty())
                .detail(l.text("Schrijft de assen van de balken, kolommen en schuine staven met hun knopen, scharnieren en opleggingen als sam-json; er zitten geen belastingen in", "Writes the axes of the beams, columns and sloping members with their nodes, hinges and supports as sam-json; there are no loads in it"))
                .dialog(),
            Command::new("file.export-energy", l.text("Energiemodel exporteren…", "Export the energy model…"), go(Message::EnergyModel))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(self.product() == Product::Modeller && !self.app.modeller.model.is_empty() && host_io::may_export())
                .detail(l.text("Schrijft de ruimten met al hun vlakken, wat erachter ligt en hun U-waarde als IFCX, voor een warmteverliesberekening", "Writes the rooms with all their surfaces, what is behind them and their U-value as IFCX, for a calculation of the heat loss"))
                .dialog(),
            Command::new("file.export-ifc4x3", l.text("Exporteren als IFC 4x3…", "Export IFC 4x3…"), go(Message::SaveIfcDialog(crate::export::IfcSchema::Ifc4x3)))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded && host_io::may_export())
                .dialog(),
        ]);
    }

    /// In an environment with Blender (the web app): a render of the file opened from Docs.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn render_page_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let go = |m: Message| Msg::App(m);
        if crate::host::renders() {
            list.push(
                Command::new("file.render-blender", l.text("Renderen met Blender", "Render with Blender"), go(Message::BlenderRender))
                    .icon(small("mesh.surface"), large("mesh.surface"))
                    .enabled(crate::host::can_render()),
            );
        }
    }
}
